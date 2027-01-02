use std::ffi::OsString;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use crate::agents;
use crate::config::Config;
use crate::docker;
use crate::environment::{self, LayerFiles};
use crate::error::{Result, SbxnError};
use crate::paths;

pub struct ProjectContext {
    pub workspace: PathBuf,
    pub state_dir: PathBuf,
    pub project_id: String,
    pub instance: String,
    pub config: Config,
    pub layers: LayerFiles,
    pub kb: Option<PathBuf>,
}

impl ProjectContext {
    pub fn load(instance: Option<&str>) -> Result<Self> {
        let cwd = std::env::current_dir()?;
        let workspace = paths::canonical_workspace(&cwd)?;
        Self::load_for_workspace(workspace, instance)
    }

    pub fn load_for_workspace(workspace: PathBuf, instance: Option<&str>) -> Result<Self> {
        let state_dir = paths::state_dir()?;
        let project_id = paths::project_id(&workspace);
        let instance = resolve_instance(instance)?;
        let config = Config::load(&state_dir)?;
        let layers = LayerFiles::new(&state_dir, &workspace);
        let kb = config.resolve_kb(&project_id);
        Ok(Self {
            workspace,
            state_dir,
            project_id,
            instance,
            config,
            layers,
            kb,
        })
    }

    pub fn project_state_dir(&self) -> PathBuf {
        self.state_dir.join("projects").join(&self.project_id)
    }

    pub fn agent_state_dir(&self) -> PathBuf {
        self.project_state_dir().join("agent-state")
    }

    pub fn instance_lock_path(&self) -> PathBuf {
        instance_lock_path(&self.state_dir, &self.project_id, &self.instance)
    }

    pub fn container_name(&self) -> String {
        if self.instance == "default" {
            format!("sbxn-{}", self.project_id)
        } else {
            format!("sbxn-{}-{}", self.project_id, self.instance)
        }
    }

    pub fn selected_agents(&self) -> Result<Vec<&'static agents::AgentRegistration>> {
        let mut selected = Vec::new();
        for id in &self.config.agents {
            let agent = agents::find(id).ok_or_else(|| {
                SbxnError::new(format!(
                    "agent '{id}' is selected in the profile but has no module"
                ))
            })?;
            if agent.info.status == agents::AgentStatus::Planned {
                return Err(SbxnError::new(format!(
                    "agent '{id}' is planned but not implemented"
                )));
            }
            selected.push(agent);
        }
        selected.sort_by_key(|a| a.info.id);
        selected.dedup_by_key(|a| a.info.id);
        Ok(selected)
    }
}

pub fn resolve_instance(arg: Option<&str>) -> Result<String> {
    let value = arg
        .map(str::to_string)
        .or_else(|| {
            std::env::var("SBXN_INSTANCE")
                .ok()
                .filter(|value| !value.is_empty())
        })
        .unwrap_or_else(|| "default".to_string());
    validate_instance_name(&value)?;
    Ok(value)
}

pub fn validate_instance_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        });
    if !valid {
        return Err(SbxnError::new(format!(
            "invalid instance name '{name}': use 1-32 lowercase letters, digits, '_' or '-', starting with a letter or digit"
        )));
    }
    Ok(())
}

fn instance_lock_path(state_dir: &Path, project_id: &str, instance: &str) -> PathBuf {
    state_dir
        .join("run")
        .join("locks")
        .join(format!("container-{project_id}-{instance}.lock"))
}

#[derive(Debug)]
pub struct Reconciled {
    pub project_image: String,
    pub container: String,
    pub kb_enabled: bool,
}

fn needs_build(tag: &str, fingerprint: &str) -> Result<bool> {
    Ok(docker::image_fingerprint(tag)?.as_deref() != Some(fingerprint))
}

fn ensure_image(state_dir: &Path, spec: &environment::build::BuildSpec) -> Result<()> {
    let _lock = environment::build::lock_tag(state_dir, &spec.tag)?;
    if !needs_build(&spec.tag, &spec.fingerprint)? {
        return Ok(());
    }
    match spec.kind {
        "base" => println!("sbxn: building base image {}", spec.tag),
        "agents" => println!("sbxn: building agent image {}", spec.tag),
        "project" => println!("sbxn: building project image {}", spec.tag),
        other => println!("sbxn: building {other} image {}", spec.tag),
    }
    let context = environment::build::BuildContext::materialize(spec)?;
    docker::build_image(
        context.dir(),
        context.dockerfile(),
        &spec.tag,
        &spec.fingerprint,
    )
}

pub fn reconcile(ctx: &ProjectContext) -> Result<Reconciled> {
    docker::ensure_engine()?;
    environment::build::cleanup_stale_contexts()?;

    if let Some(kb) = &ctx.kb {
        if !kb.is_dir() {
            return Err(SbxnError::new(format!(
                "bound knowledge base does not exist: {}",
                kb.display()
            )));
        }
    }

    let agent_state = ctx.agent_state_dir();
    paths::ensure_dir(&agent_state)?;
    ctx.layers.ensure_defaults()?;

    let selected = ctx.selected_agents()?;

    // 1. Base image: fixed sandbox bootstrap plus base mise layer.
    let base_build = environment::prepare_base_build(&ctx.layers)?;
    ensure_image(&ctx.state_dir, &base_build)?;

    // 2. Agent image: only selected agent modules.
    let (parent_tag, parent_fingerprint) =
        match environment::prepare_agent_build(&base_build.fingerprint, &selected)? {
            Some(agent_build) => {
                ensure_image(&ctx.state_dir, &agent_build)?;
                (agent_build.tag.clone(), agent_build.fingerprint.clone())
            }
            None => (base_build.tag.clone(), base_build.fingerprint.clone()),
        };

    // 3. Project layer: profile + project mise files merged by mise.
    let project_build = environment::prepare_project_build(
        &ctx.project_id,
        &parent_tag,
        &parent_fingerprint,
        &ctx.layers,
    )?;
    ensure_image(&ctx.state_dir, &project_build.build)?;
    let project_tag = project_build.build.tag.clone();
    let project_fingerprint = project_build.build.fingerprint.clone();

    // 4. Container lifecycle.
    let container = ensure_container(ctx, &project_tag, &project_fingerprint, &agent_state)?;

    Ok(Reconciled {
        project_image: project_tag,
        container,
        kb_enabled: ctx.kb.is_some(),
    })
}

fn container_signature(
    ctx: &ProjectContext,
    image_fingerprint: &str,
    kb: Option<&Path>,
    uid_gid: Option<(u32, u32)>,
) -> String {
    let kb_text = kb
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let uid_text = uid_gid.map(|(u, g)| format!("{u}:{g}")).unwrap_or_default();
    environment::sha256_hex(&[
        b"sbxn-container-v2",
        image_fingerprint.as_bytes(),
        ctx.workspace.to_string_lossy().as_bytes(),
        kb_text.as_bytes(),
        uid_text.as_bytes(),
        ctx.project_id.as_bytes(),
        ctx.instance.as_bytes(),
    ])
}

#[cfg(unix)]
fn host_uid_gid(workspace: &Path) -> Result<Option<(u32, u32)>> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(workspace)
        .map_err(|e| SbxnError::new(format!("cannot stat {}: {e}", workspace.display())))?;
    Ok(Some((meta.uid(), meta.gid())))
}

#[cfg(not(unix))]
fn host_uid_gid(_workspace: &Path) -> Result<Option<(u32, u32)>> {
    Ok(None)
}

fn ensure_container(
    ctx: &ProjectContext,
    image_tag: &str,
    image_fingerprint: &str,
    agent_state: &Path,
) -> Result<String> {
    let _lock = paths::lock_file(&ctx.instance_lock_path())?;
    let name = ctx.container_name();
    let uid_gid = host_uid_gid(&ctx.workspace)?;
    let signature = container_signature(ctx, image_fingerprint, ctx.kb.as_deref(), uid_gid);

    if let Some(existing) = docker::container_fingerprint(&name)? {
        if existing == signature {
            if !docker::container_running(&name)? {
                docker::start_container(&name)?;
            }
            return Ok(name);
        }
        println!("sbxn: recreating container {name}");
        docker::remove_container(&name)?;
    }

    let mut args: Vec<OsString> = vec![
        "run".into(),
        "-d".into(),
        "--name".into(),
        name.clone().into(),
        "--hostname".into(),
        name.clone().into(),
        "--restart".into(),
        "unless-stopped".into(),
        "--label".into(),
        format!("sbxn.signature={signature}").into(),
        "--label".into(),
        format!("sbxn.project={}", ctx.project_id).into(),
        "--label".into(),
        format!("sbxn.instance={}", ctx.instance).into(),
        "--workdir".into(),
        "/workspace".into(),
    ];

    if let Some((uid, gid)) = uid_gid {
        args.push("--user".into());
        args.push(format!("{uid}:{gid}").into());
    }

    let envs = [
        "HOME=/agent-state/home",
        "XDG_CONFIG_HOME=/agent-state/config",
        "XDG_DATA_HOME=/agent-state/data",
        "XDG_STATE_HOME=/agent-state/state",
        "XDG_CACHE_HOME=/agent-state/cache",
        "CLAUDE_CONFIG_DIR=/agent-state/claude",
        "CODEX_HOME=/agent-state/codex",
        "TMPDIR=/agent-state/tmp",
        "SBXN_AGENT_STATE=/agent-state",
        "LANG=C.UTF-8",
        "LC_ALL=C.UTF-8",
    ];
    for env in envs {
        args.push("--env".into());
        args.push(env.into());
    }
    args.push("--env".into());
    args.push(format!("SBXN_PROJECT_ID={}", ctx.project_id).into());
    args.push("--env".into());
    args.push(
        format!(
            "SBXN_KB_ENABLED={}",
            if ctx.kb.is_some() { "1" } else { "0" }
        )
        .into(),
    );
    args.push("--env".into());
    args.push("SBXN_KB_DIR=/opt/sbxn/kb".into());

    args.push("--mount".into());
    args.push(
        format!(
            "type=bind,source={},target=/workspace",
            ctx.workspace.display()
        )
        .into(),
    );
    args.push("--mount".into());
    args.push(
        format!(
            "type=bind,source={},target=/agent-state",
            agent_state.display()
        )
        .into(),
    );
    if let Some(kb) = &ctx.kb {
        args.push("--mount".into());
        args.push(
            format!(
                "type=bind,source={},target=/opt/sbxn/kb,readonly",
                kb.display()
            )
            .into(),
        );
    }

    args.push(image_tag.into());
    args.push("sleep".into());
    args.push("infinity".into());

    println!("sbxn: starting container {name}");
    docker::run_container(&args)?;
    if !docker::container_running(&name)? {
        let logs = docker::read_container_logs(&name);
        return Err(SbxnError::new(format!(
            "container {name} exited immediately{}",
            if logs.is_empty() {
                String::new()
            } else {
                format!(":\n{logs}")
            }
        )));
    }
    Ok(name)
}

pub fn down_instance(ctx: &ProjectContext) -> Result<String> {
    docker::ensure_engine()?;
    let name = ctx.container_name();
    let _lock = paths::lock_file(&ctx.instance_lock_path())?;
    docker::remove_container(&name)?;
    Ok(name)
}

pub fn down_all(ctx: &ProjectContext) -> Result<Vec<String>> {
    docker::ensure_engine()?;
    let containers = docker::project_containers(&ctx.project_id)?;
    let mut removed = Vec::new();
    for container in containers {
        let instance = container.instance.as_deref().unwrap_or("default");
        let _lock = paths::lock_file(&instance_lock_path(
            &ctx.state_dir,
            &ctx.project_id,
            instance,
        ))?;
        docker::remove_container(&container.name)?;
        removed.push(container.name);
    }
    Ok(removed)
}

pub fn exec_in_container(container: &str, command: Option<&[String]>) -> Result<i32> {
    let mut args: Vec<OsString> = vec!["-i".into()];
    if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
        args.push("-t".into());
    }
    args.push("--workdir".into());
    args.push("/workspace".into());
    args.push(container.into());
    match command {
        Some(cmd) if !cmd.is_empty() => {
            for part in cmd {
                args.push(part.into());
            }
        }
        _ => args.push("bash".into()),
    }
    docker::exec_container(&args)
}
