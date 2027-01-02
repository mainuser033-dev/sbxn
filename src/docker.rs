use std::ffi::OsString;
use std::io::ErrorKind;
use std::process::{Command, Output, Stdio};

use crate::error::{Result, SbxnError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockerState {
    CliUnavailable { detail: String },
    EngineUnavailable { detail: String },
    Ready { version: String },
}

impl DockerState {
    pub fn is_ready(&self) -> bool {
        matches!(self, DockerState::Ready { .. })
    }

    pub fn status_line(&self) -> String {
        match self {
            DockerState::CliUnavailable { detail } => {
                let base = "Docker CLI is unavailable — install Docker and retry";
                if detail.is_empty() || detail == "not found in PATH" {
                    base.to_string()
                } else {
                    format!("{base}: {detail}")
                }
            }
            DockerState::EngineUnavailable { detail } => {
                let base = "Docker Engine is unavailable — start Docker Desktop and retry";
                if detail.is_empty() {
                    base.to_string()
                } else {
                    format!("{base}: {detail}")
                }
            }
            DockerState::Ready { version } => format!("ready (Engine {version})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSummary {
    pub name: String,
    pub state: String,
    pub instance: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DockerCli {
    program: OsString,
}

impl DockerCli {
    pub fn new() -> Self {
        Self {
            program: OsString::from("docker"),
        }
    }

    #[cfg(test)]
    fn with_program(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
        }
    }

    pub fn probe(&self) -> DockerState {
        let output = Command::new(&self.program)
            .args(["info", "--format", "{{.ServerVersion}}"])
            .stdin(Stdio::null())
            .output();
        match output {
            Ok(output) if output.status.success() => {
                let version = output_text(&output);
                DockerState::Ready {
                    version: if version.is_empty() {
                        "unknown".to_string()
                    } else {
                        version
                    },
                }
            }
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let stdout = String::from_utf8_lossy(&output.stdout);
                let detail = if !stderr.trim().is_empty() {
                    concise_detail(&stderr)
                } else {
                    concise_detail(&stdout)
                };
                DockerState::EngineUnavailable { detail }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => DockerState::CliUnavailable {
                detail: "not found in PATH".to_string(),
            },
            Err(error) => DockerState::CliUnavailable {
                detail: concise_detail(&error.to_string()),
            },
        }
    }

    pub fn ensure_engine(&self) -> Result<()> {
        match self.probe() {
            DockerState::Ready { .. } => Ok(()),
            state => Err(SbxnError::new(state.status_line())),
        }
    }

    fn run_capture(&self, args: &[OsString]) -> Result<Output> {
        Command::new(&self.program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| SbxnError::new(format!("failed to run docker: {e}")))
    }

    pub fn build_image(
        &self,
        context_dir: &std::path::Path,
        dockerfile: &std::path::Path,
        tag: &str,
        fingerprint: &str,
    ) -> Result<()> {
        let status = Command::new(&self.program)
            .arg("build")
            .arg("--label")
            .arg(format!("sbxn.fingerprint={fingerprint}"))
            .arg("-f")
            .arg(dockerfile)
            .arg("-t")
            .arg(tag)
            .arg(context_dir)
            .stdin(Stdio::null())
            .status()
            .map_err(|e| SbxnError::new(format!("failed to run docker build: {e}")))?;
        if !status.success() {
            return Err(SbxnError::new(format!(
                "docker build failed for {tag} with status {status}"
            )));
        }
        Ok(())
    }

    pub fn image_fingerprint(&self, tag: &str) -> Result<Option<String>> {
        let output = self.run_capture(&[
            OsString::from("image"),
            OsString::from("inspect"),
            OsString::from("--format"),
            OsString::from("{{index .Config.Labels \"sbxn.fingerprint\"}}"),
            OsString::from(tag),
        ])?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if is_missing_error(&stderr) {
                return Ok(None);
            }
            return Err(SbxnError::new(format!(
                "docker image inspect {tag} failed: {}",
                stderr.trim()
            )));
        }
        let value = output_text(&output);
        if value.is_empty() || value == "<no value>" {
            Ok(None)
        } else {
            Ok(Some(value))
        }
    }

    pub fn container_fingerprint(&self, name: &str) -> Result<Option<String>> {
        let output = self.run_capture(&[
            OsString::from("container"),
            OsString::from("inspect"),
            OsString::from("--format"),
            OsString::from("{{index .Config.Labels \"sbxn.signature\"}}"),
            OsString::from(name),
        ])?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if is_missing_error(&stderr) {
                return Ok(None);
            }
            return Err(SbxnError::new(format!(
                "docker container inspect {name} failed: {}",
                stderr.trim()
            )));
        }
        let value = output_text(&output);
        if value.is_empty() || value == "<no value>" {
            Ok(None)
        } else {
            Ok(Some(value))
        }
    }

    pub fn container_running(&self, name: &str) -> Result<bool> {
        let output = self.run_capture(&[
            OsString::from("container"),
            OsString::from("inspect"),
            OsString::from("--format"),
            OsString::from("{{.State.Running}}"),
            OsString::from(name),
        ])?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if is_missing_error(&stderr) {
                return Ok(false);
            }
            return Err(SbxnError::new(format!(
                "docker container inspect {name} failed: {}",
                stderr.trim()
            )));
        }
        Ok(output_text(&output) == "true")
    }

    pub fn read_container_logs(&self, name: &str) -> String {
        match self.run_capture(&[
            OsString::from("logs"),
            OsString::from("--tail"),
            OsString::from("40"),
            OsString::from(name),
        ]) {
            Ok(output) => {
                let mut text = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if !stderr.is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&stderr);
                }
                text
            }
            Err(_) => String::new(),
        }
    }

    pub fn project_containers(&self, project_id: &str) -> Result<Vec<ContainerSummary>> {
        let output = self.run_capture(&[
            OsString::from("ps"),
            OsString::from("-a"),
            OsString::from("--filter"),
            OsString::from(format!("label=sbxn.project={project_id}")),
            OsString::from("--format"),
            OsString::from("{{.Names}}\t{{.State}}\t{{.Label \"sbxn.instance\"}}"),
        ])?;
        if !output.status.success() {
            return Err(SbxnError::new(format!(
                "docker ps failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        let mut containers = Vec::new();
        for line in output_text(&output).lines() {
            let mut parts = line.split('\t');
            let Some(name) = parts.next().filter(|value| !value.is_empty()) else {
                continue;
            };
            let state = parts
                .next()
                .filter(|value| !value.is_empty())
                .unwrap_or("unknown")
                .to_string();
            let instance = parts
                .next()
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            containers.push(ContainerSummary {
                name: name.to_string(),
                state,
                instance,
            });
        }
        Ok(containers)
    }

    pub fn remove_container(&self, name: &str) -> Result<()> {
        let output = self.run_capture(&[
            OsString::from("rm"),
            OsString::from("-f"),
            OsString::from(name),
        ])?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.to_ascii_lowercase().contains("no such container") {
                return Err(SbxnError::new(format!(
                    "docker rm -f {name} failed: {}",
                    stderr.trim()
                )));
            }
        }
        Ok(())
    }

    pub fn start_container(&self, name: &str) -> Result<()> {
        let output = self.run_capture(&[OsString::from("start"), OsString::from(name)])?;
        if !output.status.success() {
            return Err(SbxnError::new(format!(
                "docker start {name} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(())
    }

    pub fn run_container(&self, args: &[OsString]) -> Result<()> {
        let output = self.run_capture(args)?;
        if !output.status.success() {
            return Err(SbxnError::new(format!(
                "docker run failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        Ok(())
    }

    pub fn exec_container(&self, args: &[OsString]) -> Result<i32> {
        let status = Command::new(&self.program)
            .arg("exec")
            .args(args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map_err(|e| SbxnError::new(format!("failed to run docker exec: {e}")))?;
        Ok(status.code().unwrap_or(1))
    }
}

impl Default for DockerCli {
    fn default() -> Self {
        Self::new()
    }
}

pub fn probe() -> DockerState {
    DockerCli::new().probe()
}

pub fn ensure_engine() -> Result<()> {
    DockerCli::new().ensure_engine()
}

pub fn build_image(
    context_dir: &std::path::Path,
    dockerfile: &std::path::Path,
    tag: &str,
    fingerprint: &str,
) -> Result<()> {
    DockerCli::new().build_image(context_dir, dockerfile, tag, fingerprint)
}

pub fn image_fingerprint(tag: &str) -> Result<Option<String>> {
    DockerCli::new().image_fingerprint(tag)
}

pub fn container_fingerprint(name: &str) -> Result<Option<String>> {
    DockerCli::new().container_fingerprint(name)
}

pub fn container_running(name: &str) -> Result<bool> {
    DockerCli::new().container_running(name)
}

pub fn read_container_logs(name: &str) -> String {
    DockerCli::new().read_container_logs(name)
}

pub fn project_containers(project_id: &str) -> Result<Vec<ContainerSummary>> {
    DockerCli::new().project_containers(project_id)
}

pub fn remove_container(name: &str) -> Result<()> {
    DockerCli::new().remove_container(name)
}

pub fn start_container(name: &str) -> Result<()> {
    DockerCli::new().start_container(name)
}

pub fn run_container(args: &[OsString]) -> Result<()> {
    DockerCli::new().run_container(args)
}

pub fn exec_container(args: &[OsString]) -> Result<i32> {
    DockerCli::new().exec_container(args)
}

fn output_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn is_missing_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("no such image")
        || lower.contains("no such container")
        || lower.contains("no such object")
}

fn concise_detail(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    let mut out: String = line.chars().take(240).collect();
    if line.chars().count() > 240 {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sbxn-docker-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    fn docker_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[cfg(unix)]
    fn fake_docker(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let path = dir.join(format!(
            "docker-{}",
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn probe_distinguishes_ready_engine_unavailable_and_cli_missing() {
        let _guard = docker_test_lock();
        let dir = temp_dir("probe");
        let ready = fake_docker(&dir, "echo 27.1.0\nexit 0\n");
        assert_eq!(
            DockerCli::with_program(&ready).probe(),
            DockerState::Ready {
                version: "27.1.0".to_string()
            }
        );

        let down = fake_docker(
            &dir,
            "echo 'Cannot connect to the Docker daemon' >&2\nexit 1\n",
        );
        let state = DockerCli::with_program(&down).probe();
        assert!(matches!(state, DockerState::EngineUnavailable { .. }));
        assert!(state
            .status_line()
            .contains("Docker Engine is unavailable — start Docker Desktop and retry"));
        assert!(state.status_line().contains("Cannot connect"));

        let missing = dir.join("missing-docker");
        let state = DockerCli::with_program(&missing).probe();
        assert!(matches!(state, DockerState::CliUnavailable { .. }));
        assert!(state
            .status_line()
            .contains("Docker CLI is unavailable — install Docker"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn inspect_classifies_missing_objects_separately_from_daemon_errors() {
        let _guard = docker_test_lock();
        let dir = temp_dir("inspect");
        let missing = fake_docker(
            &dir,
            "echo 'Error response from daemon: No such image: demo:latest' >&2\nexit 1\n",
        );
        let cli = DockerCli::with_program(&missing);
        assert_eq!(cli.image_fingerprint("demo:latest").unwrap(), None);
        assert_eq!(cli.container_fingerprint("demo").unwrap(), None);
        assert!(!cli.container_running("demo").unwrap());

        let daemon_error = fake_docker(
            &dir,
            "echo 'Cannot connect to the Docker daemon' >&2\nexit 1\n",
        );
        let cli = DockerCli::with_program(&daemon_error);
        assert!(cli.image_fingerprint("demo:latest").is_err());
        assert!(cli.container_fingerprint("demo").is_err());
        assert!(cli.container_running("demo").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn ensure_engine_returns_actionable_error() {
        let _guard = docker_test_lock();
        let dir = temp_dir("ensure");
        let down = fake_docker(&dir, "echo 'daemon down' >&2\nexit 1\n");
        let error = DockerCli::with_program(&down)
            .ensure_engine()
            .unwrap_err()
            .to_string();
        assert!(error.contains("Docker Engine is unavailable"), "{error}");
        assert!(error.contains("start Docker Desktop and retry"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    struct PathRestore(Option<OsString>);

    #[cfg(unix)]
    impl Drop for PathRestore {
        fn drop(&mut self) {
            match &self.0 {
                Some(value) => std::env::set_var("PATH", value),
                None => std::env::remove_var("PATH"),
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn probe_resolves_docker_cli_from_path() {
        let _guard = docker_test_lock();
        let dir = temp_dir("path");
        let docker = dir.join("docker");
        fs::write(
            &docker,
            "#!/bin/sh\necho 'Cannot connect to the Docker daemon' >&2\nexit 1\n",
        )
        .unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let restore = PathRestore(std::env::var_os("PATH"));
        std::env::set_var("PATH", &dir);
        let state = probe();
        drop(restore);
        assert!(matches!(state, DockerState::EngineUnavailable { .. }));
        assert!(state.status_line().contains("Docker Engine is unavailable"));
        let _ = fs::remove_dir_all(&dir);
    }
}
