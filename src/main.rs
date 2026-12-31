mod agents;
mod config;
mod docker;
mod environment;
mod error;
mod paths;
mod reconcile;

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::config::{validate_kb, KbBinding};
use crate::error::{Result, SbxnError};
use crate::reconcile::ProjectContext;

const KNOWN_COMMANDS: &[&str] = &[
    "connect",
    "disconnect",
    "up",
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
    /// Reconcile images and the container without attaching
    Up,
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

#[derive(Subcommand)]
enum ToolsCommand {
    /// List layers and declared tools/packages
    List,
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

fn dispatch(args: Vec<OsString>) -> Result<i32> {
    let Some(first) = args.first() else {
        return run_shell_or_command(None);
    };
    let first_text = first.to_string_lossy();
    let needs_cli = KNOWN_COMMANDS.contains(&first_text.as_ref()) || first_text.starts_with('-');

    if !needs_cli {
        let command: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        return run_shell_or_command(Some(&command));
    }

    let mut argv: Vec<OsString> = vec!["sbxn".into()];
    argv.extend(args);
    let cli = Cli::parse_from(argv);
    match cli.command {
        None => run_shell_or_command(None),
        Some(Command::Connect { path, default }) => cmd_connect(&path, default),
        Some(Command::Disconnect { default }) => cmd_disconnect(default),
        Some(Command::Up) => cmd_up(),
        Some(Command::Status) => cmd_status(),
        Some(Command::Agents { command }) => cmd_agents(command),
        Some(Command::Tools { command }) => cmd_tools(command),
    }
}

fn run_shell_or_command(command: Option<&[String]>) -> Result<i32> {
    let ctx = ProjectContext::load()?;
    let reconciled = reconcile::reconcile(&ctx)?;
    reconcile::exec_in_container(&reconciled.container, command)
}

fn cmd_connect(path: &std::path::Path, default: bool) -> Result<i32> {
    let ctx = ProjectContext::load()?;
    let kb = validate_kb(path)?;
    let mut config = ctx.config.clone();
    if default {
        config.kb_default = Some(kb.clone());
        config.save(&ctx.state_dir)?;
        println!("knowledge base default set to {}", kb.display());
    } else {
        config.project_mut(&ctx.project_id, &ctx.workspace).kb =
            KbBinding::Bound { path: kb.clone() };
        config.save(&ctx.state_dir)?;
        println!(
            "project {} bound to knowledge base {}",
            ctx.project_id,
            kb.display()
        );
    }
    Ok(0)
}

fn cmd_disconnect(default: bool) -> Result<i32> {
    let ctx = ProjectContext::load()?;
    let mut config = ctx.config.clone();
    if default {
        config.kb_default = None;
        config.save(&ctx.state_dir)?;
        println!("knowledge base default cleared");
    } else {
        config.project_mut(&ctx.project_id, &ctx.workspace).kb = KbBinding::Disabled;
        config.save(&ctx.state_dir)?;
        println!("knowledge base disabled for project {}", ctx.project_id);
    }
    Ok(0)
}

fn cmd_up() -> Result<i32> {
    let ctx = ProjectContext::load()?;
    let result = reconcile::reconcile(&ctx)?;
    println!(
        "ready: image={} container={} kb={}",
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

fn cmd_status() -> Result<i32> {
    let ctx = ProjectContext::load()?;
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
    match environment::layer_summaries(&ctx.layers) {
        Ok(summaries) => {
            for summary in summaries {
                let state = if summary.exists {
                    if summary.is_empty() {
                        "empty"
                    } else {
                        "configured"
                    }
                } else {
                    "missing"
                };
                println!("  {}: {} ({state})", summary.name, summary.path.display());
                for (tool, version) in &summary.tools {
                    println!("    tool {tool} = {version}");
                }
                for (package, version) in &summary.packages {
                    println!("    package {package} = {version}");
                }
            }
        }
        Err(error) => println!("  error reading layers: {error}"),
    }

    let docker_available = docker::ensure_available().is_ok();
    if !docker_available {
        println!("docker: unavailable");
    } else {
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
        let container = ctx.container_name();
        match docker::container_running(&container) {
            Ok(true) => println!("container: {container} running"),
            Ok(false) => println!("container: {container} stopped or absent"),
            Err(error) => println!("container: {container} error: {error}"),
        }
    }

    let mut warnings = Vec::new();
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
    if let Ok(summary) = environment::summarize_layer("base", &ctx.layers.base) {
        if summary.exists && summary.is_empty() {
            warnings.push(
                "base layer is empty; the sandbox may be missing bootstrap packages".to_string(),
            );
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
            let ctx = ProjectContext::load()?;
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
            let ctx = ProjectContext::load()?;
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
            let mut config = ctx.config.clone();
            config.agents = selected.clone();
            config.save(&ctx.state_dir)?;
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
    match command.unwrap_or(ToolsCommand::List) {
        ToolsCommand::List => {
            let ctx = ProjectContext::load()?;
            ctx.layers.ensure_defaults()?;
            for summary in environment::layer_summaries(&ctx.layers)? {
                println!("{}: {}", summary.name, summary.path.display());
                if summary.is_empty() {
                    println!("  (empty)");
                }
                for (tool, version) in &summary.tools {
                    println!("  tool {tool} = {version}");
                }
                for (package, version) in &summary.packages {
                    println!("  package {package} = {version}");
                }
            }
            Ok(0)
        }
    }
}
