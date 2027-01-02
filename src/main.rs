mod agents;
mod config;
mod docker;
mod environment;
mod error;
mod paths;
mod reconcile;
mod tools;

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::config::{validate_kb, Config, KbBinding};
use crate::environment::model::StorageId;
use crate::error::{Result, SbxnError};
use crate::reconcile::ProjectContext;
use crate::tools::ToolsCommand;

const KNOWN_COMMANDS: &[&str] = &[
    "connect",
    "disconnect",
    "up",
    "down",
    "status",
    "agents",
    "tools",
    "help",
];

#[derive(Parser)]
#[command(
    name = "sbxn",
    version,
    about = "Isolated development environment manager for coding agents"
)]
struct Cli {
    /// Container instance name (default: SBXN_INSTANCE or "default")
    #[arg(short = 'i', long = "instance", global = true, value_name = "NAME")]
    instance: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Bind the current project (or the user default) to a knowledge base
    Connect {
        path: PathBuf,
        /// Set the user default knowledge base instead of the project binding
        #[arg(long)]
        default: bool,
    },
    /// Disable the knowledge base in the current project (or clear the user default)
    Disconnect {
        /// Clear the user default knowledge base
        #[arg(long)]
        default: bool,
    },
    /// Reconcile images and the selected container instance without attaching
    Up,
    /// Remove the selected container instance, or all project containers
    Down {
        /// Remove all containers belonging to the current project
        #[arg(long)]
        all: bool,
    },
    /// Show bindings, agents, layers, and reconcile state
    Status,
    /// Manage the global agent profile
    Agents {
        #[command(subcommand)]
        command: Option<AgentsCommand>,
    },
    /// Inspect mise tool layers
    Tools {
        #[command(subcommand)]
        command: Option<ToolsCommand>,
    },
}

#[derive(Subcommand)]
enum AgentsCommand {
    /// List available agents and selection state
    List,
    /// Set selected agents; an empty list clears the profile
    Set { ids: Vec<String> },
}

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let code = match dispatch(args) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("sbxn: error: {error}");
            1
        }
    };
    ExitCode::from(code as u8)
}

fn dispatch(mut args: Vec<OsString>) -> Result<i32> {
    let mut leading_instance: Option<String> = None;
    while let Some(first) = args.first() {
        let Some(text) = first.to_str() else { break };
        if text == "-i" || text == "--instance" {
            let Some(value) = args
                .get(1)
                .map(|value| value.to_string_lossy().into_owned())
            else {
                return Err(SbxnError::new(format!(
                    "option '{text}' requires an instance name"
                )));
            };
            args.drain(0..2);
            leading_instance = Some(value);
        } else if let Some(value) = text.strip_prefix("--instance=").map(str::to_string) {
            args.remove(0);
            leading_instance = Some(value);
        } else {
            break;
        }
    }

    let Some(first) = args.first() else {
        return run_shell_or_command(leading_instance.as_deref(), None);
    };
    let first_text = first.to_string_lossy();
    let needs_cli = KNOWN_COMMANDS.contains(&first_text.as_ref()) || first_text.starts_with('-');

    if !needs_cli {
        let command: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        return run_shell_or_command(leading_instance.as_deref(), Some(&command));
    }

    let mut argv: Vec<OsString> = vec!["sbxn".into()];
    argv.extend(args);
    let cli = Cli::parse_from(argv);
    let instance = cli.instance.or(leading_instance);
    match cli.command {
        None => run_shell_or_command(instance.as_deref(), None),
        Some(Command::Connect { path, default }) => cmd_connect(&path, default),
        Some(Command::Disconnect { default }) => cmd_disconnect(default),
        Some(Command::Up) => cmd_up(instance.as_deref()),
        Some(Command::Down { all }) => cmd_down(instance.as_deref(), all),
        Some(Command::Status) => cmd_status(),
        Some(Command::Agents { command }) => cmd_agents(command),
        Some(Command::Tools { command }) => cmd_tools(command),
    }
}

fn run_shell_or_command(instance: Option<&str>, command: Option<&[String]>) -> Result<i32> {
    let ctx = ProjectContext::load(instance)?;
    let reconciled = reconcile::reconcile(&ctx)?;
    reconcile::exec_in_container(&reconciled.container, command)
}

fn cmd_connect(path: &std::path::Path, default: bool) -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    let kb = validate_kb(path)?;
    if default {
        Config::update(&ctx.state_dir, |config| {
            config.kb_default = Some(kb.clone());
            Ok(())
        })?;
        println!("knowledge base default set to {}", kb.display());
    } else {
        Config::update(&ctx.state_dir, |config| {
            config.project_mut(&ctx.project_id).kb = KbBinding::Bound { path: kb.clone() };
            Ok(())
        })?;
        println!(
            "project {} bound to knowledge base {}",
            ctx.project_id,
            kb.display()
        );
    }
    Ok(0)
}

fn cmd_disconnect(default: bool) -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    if default {
        Config::update(&ctx.state_dir, |config| {
            config.kb_default = None;
            Ok(())
        })?;
        println!("knowledge base default cleared");
    } else {
        Config::update(&ctx.state_dir, |config| {
            config.project_mut(&ctx.project_id).kb = KbBinding::Disabled;
            Ok(())
        })?;
        println!("knowledge base disabled for project {}", ctx.project_id);
    }
    Ok(0)
}

fn cmd_up(instance: Option<&str>) -> Result<i32> {
    let ctx = ProjectContext::load(instance)?;
    let result = reconcile::reconcile(&ctx)?;
    println!(
        "ready: instance={} image={} container={} kb={}",
        ctx.instance,
        result.project_image,
        result.container,
        if result.kb_enabled {
            "enabled"
        } else {
            "disabled"
        }
    );
    Ok(0)
}

fn cmd_down(instance: Option<&str>, all: bool) -> Result<i32> {
    if all {
        if instance.is_some() {
            return Err(SbxnError::new(
                "down --all cannot be combined with an instance name",
            ));
        }
        let ctx = ProjectContext::load(Some("default"))?;
        let removed = reconcile::down_all(&ctx)?;
        if removed.is_empty() {
            println!("no containers for project {}", ctx.project_id);
        } else {
            for name in removed {
                println!("removed container {name}");
            }
        }
        return Ok(0);
    }
    let ctx = ProjectContext::load(instance)?;
    let name = reconcile::down_instance(&ctx)?;
    println!("container {name} removed or absent");
    Ok(0)
}

fn cmd_status() -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    let mut warnings = Vec::new();
    let project = ctx.config.project(&ctx.project_id);
    let kb_source = match project.map(|p| &p.kb) {
        Some(KbBinding::Disabled) => "project: disabled",
        Some(KbBinding::Bound { .. }) => "project: bound",
        Some(KbBinding::Inherit) => {
            if ctx.config.kb_default.is_some() {
                "inherited default"
            } else {
                "none"
            }
        }
        None => {
            if ctx.config.kb_default.is_some() {
                "inherited default"
            } else {
                "none"
            }
        }
    };

    println!("workspace: {}", ctx.workspace.display());
    println!("project-id: {}", ctx.project_id);
    match &ctx.kb {
        Some(path) => println!("knowledge-base: enabled {} ({kb_source})", path.display()),
        None => println!("knowledge-base: disabled ({kb_source})"),
    }
    if ctx.config.agents.is_empty() {
        println!("agents: none");
    } else {
        println!("agents: {}", ctx.config.agents.join(", "));
    }

    println!("tool-layers:");
    for (label, path) in [
        ("base", &ctx.layers.base),
        ("profile", &ctx.layers.profile),
        ("project mise", &ctx.layers.project_mise),
        ("project .tool-versions", &ctx.layers.project_tool_versions),
    ] {
        let state = if path.is_file() { "present" } else { "missing" };
        println!("  {label}: {} ({state})", path.display());
    }

    let mut all_declarations = None;
    match environment::service::current_effective(&ctx.layers) {
        Ok(effective) => {
            tools::print_environment_values(&effective);
            all_declarations = environment::service::all_declarations(&ctx.layers).ok();
            let scan = tools::pending_suggestions(&ctx, &effective);
            warnings.extend(scan.warnings);
            if !scan.suggestions.is_empty() {
                println!(
                    "suggestions: {} pending (run sbxn tools edit)",
                    scan.suggestions.len()
                );
            }
        }
        Err(error) => warnings.push(format!("cannot resolve tool environment: {error}")),
    }

    let docker_state = docker::probe();
    println!("docker: {}", docker_state.status_line());
    if docker_state.is_ready() {
        let tags = [
            ("base", environment::BASE_TAG.to_string()),
            (
                "agents",
                if ctx.config.agents.is_empty() {
                    "not used".to_string()
                } else {
                    environment::AGENTS_TAG.to_string()
                },
            ),
            ("project", environment::project_tag(&ctx.project_id)),
        ];
        for (label, tag) in tags {
            if tag == "not used" {
                println!("image {label}: not used (no agents selected)");
                continue;
            }
            match docker::image_fingerprint(&tag) {
                Ok(Some(fp)) => println!(
                    "image {label}: {tag} fingerprint={}",
                    &fp[..fp.len().min(12)]
                ),
                Ok(None) => println!("image {label}: {tag} (not built)"),
                Err(error) => println!("image {label}: error: {error}"),
            }
        }
        match docker::project_containers(&ctx.project_id) {
            Ok(containers) if containers.is_empty() => println!("containers: none"),
            Ok(containers) => {
                for container in containers {
                    let instance = container.instance.unwrap_or_else(|| "default".to_string());
                    println!(
                        "container: {} (instance {instance}, {})",
                        container.name, container.state
                    );
                }
            }
            Err(error) => println!("containers: error: {error}"),
        }
    } else {
        if ctx.config.agents.is_empty() {
            println!("image agents: not used (no agents selected)");
        } else {
            println!("image agents: unknown");
        }
        println!("image base: unknown");
        println!("image project: unknown");
        println!("containers: unknown");
    }

    if let Some(kb) = &ctx.kb {
        if !kb.is_dir() {
            warnings.push(format!(
                "bound knowledge base does not exist: {}",
                kb.display()
            ));
        }
    }
    if !ctx.layers.base.is_file() {
        warnings.push(format!(
            "base layer is missing: {}",
            ctx.layers.base.display()
        ));
    }
    if !ctx.layers.profile.is_file() {
        warnings.push(format!(
            "profile layer is missing: {}",
            ctx.layers.profile.display()
        ));
    }
    if ctx.layers.base.is_file() {
        if let Some(declarations) = &all_declarations {
            if !declarations
                .iter()
                .any(|declaration| declaration.source == StorageId::Base)
            {
                warnings.push(
                    "base layer is empty; the sandbox may be missing bootstrap packages"
                        .to_string(),
                );
            }
        }
    }
    for warning in warnings {
        println!("warning: {warning}");
    }
    Ok(0)
}

fn cmd_agents(command: Option<AgentsCommand>) -> Result<i32> {
    match command.unwrap_or(AgentsCommand::List) {
        AgentsCommand::List => {
            let ctx = ProjectContext::load(None)?;
            for agent in agents::all() {
                let selected = ctx.config.agents.iter().any(|id| id == agent.info.id);
                println!(
                    "{} {:<10} {:<11} {:<10} {}",
                    if selected { "*" } else { " " },
                    agent.info.id,
                    agent.info.name,
                    agent.info.status,
                    agent.info.summary
                );
            }
            Ok(0)
        }
        AgentsCommand::Set { ids } => {
            let ctx = ProjectContext::load(None)?;
            let mut selected = Vec::new();
            for id in &ids {
                let agent = agents::find(id)
                    .ok_or_else(|| SbxnError::new(format!("unknown agent '{id}'")))?;
                if agent.info.status == agents::AgentStatus::Planned {
                    return Err(SbxnError::new(format!(
                        "agent '{id}' is planned and cannot be selected yet"
                    )));
                }
                if !selected.contains(id) {
                    selected.push(id.clone());
                }
            }
            Config::update(&ctx.state_dir, |config| {
                config.agents = selected.clone();
                Ok(())
            })?;
            if selected.is_empty() {
                println!("agent profile cleared");
            } else {
                println!("agent profile set to: {}", selected.join(", "));
            }
            Ok(0)
        }
    }
}

fn cmd_tools(command: Option<ToolsCommand>) -> Result<i32> {
    tools::run(command.unwrap_or(ToolsCommand::List))
}
