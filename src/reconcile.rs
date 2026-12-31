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
    pub config: Config,
    pub layers: LayerFiles,
    pub kb: Option<PathBuf>,
}

impl ProjectContext {
    pub fn load() -> Result<Self> {
        let cwd = std::env::current_dir()?;
        let workspace = paths::canonical_workspace(&cwd)?;
        Self::load_for_workspace(workspace)
    }

    pub fn load_for_workspace(workspace: PathBuf) -> Result<Self> {
        let state_dir = paths::state_dir()?;
        let project_id = paths::project_id(&workspace);
        let config = Config::load(&state_dir)?;
        let layers = LayerFiles::new(&state_dir, &workspace);
        let kb = config.resolve_kb(&project_id);
        Ok(Self {
            workspace,
            state_dir,
            project_id,
            config,
            layers,
            kb,
        })
    }

    pub fn agent_state_dir(&self) -> PathBuf {
        self.state_dir
            .join("projects")
            .join(&self.project_id)
            .join("agent-state")
    }

    pub fn container_name(&self) -> String {
        format!("sbxn-{}", self.project_id)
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

#[derive(Debug)]
pub struct Reconciled {
    pub project_image: String,
    pub container: String,
    pub kb_enabled: bool,
}

fn needs_build(tag: &str, fingerprint: &str) -> Result<bool> {
    Ok(docker::image_fingerprint(tag)?.as_deref() != Some(fingerprint))
}

pub fn reconcile(ctx: &ProjectContext) -> Result<Reconciled> {
    docker::ensure_available()?;
    paths::ensure_dir(&ctx.state_dir)?;
    paths::ensure_dir(&ctx.workspace)?;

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

    let selected = ctx.selected_agents()?;

    // 1. Base image: fixed sandbox bootstrap plus base mise layer.
    let base_build = environment::prepare_base_build(&ctx.state_dir, &ctx.layers)?;
    if needs_build(&base_build.tag, &base_build.fingerprint)? {
        println!("sbxn: building base image {}", base_build.tag);
        docker::build_image(
            &base_build.dir,
            &base_build.dockerfile,
            &base_build.tag,
            &base_build.fingerprint,
            "base",
        )?;
    }

    // 2. Agent image: only selected agent modules.
    let (parent_tag, parent_fingerprint) =
        match environment::prepare_agent_build(&ctx.state_dir, &base_build.fingerprint, &selected)?
        {
            Some(agent_build) => {
                if needs_build(&agent_build.tag, &agent_build.fingerprint)? {
                    println!("sbxn: building agent image {}", agent_build.tag);
                    docker::build_image(
                        &agent_build.dir,
                        &agent_build.dockerfile,
                        &agent_build.tag,
                        &agent_build.fingerprint,
                        "agents",
                    )?;
                }
                (agent_build.tag, agent_build.fingerprint)
            }
            None => (base_build.tag.clone(), base_build.fingerprint.clone()),
        };

    // 3. Project layer: profile + project mise files merged by mise.
    let project_build = environment::prepare_project_build(
        &ctx.state_dir,
        &ctx.project_id,
        &parent_tag,
        &parent_fingerprint,
        &ctx.layers,
    )?;
    let project_tag = project_build.build.tag.clone();
    let project_fingerprint = project_build.build.fingerprint.clone();
    if needs_build(&project_tag, &project_fingerprint)? {
        println!("sbxn: building project image {project_tag}");
        docker::build_image(
            &project_build.build.dir,
            &project_build.build.dockerfile,
            &project_tag,
            &project_fingerprint,
            "project",
        )?;
    }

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
        b"sbxn-container-v1",
        image_fingerprint.as_bytes(),
        ctx.workspace.to_string_lossy().as_bytes(),
        kb_text.as_bytes(),
        uid_text.as_bytes(),
        ctx.project_id.as_bytes(),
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
        "--label".into(),
        format!("sbxn.signature={signature}").into(),
        "--label".into(),
        format!("sbxn.project={}", ctx.project_id).into(),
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
