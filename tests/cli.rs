use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

static COUNTER: AtomicU64 = AtomicU64::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

struct TestEnv {
    root: PathBuf,
    workspace: PathBuf,
    state: PathBuf,
    _guard: MutexGuard<'static, ()>,
}

impl TestEnv {
    fn new(name: &str) -> Self {
        let guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = std::env::temp_dir().join(format!(
            "sbxn-cli-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        let workspace = root.join("workspace");
        let state = root.join("state");
        fs::create_dir_all(&workspace).unwrap();
        fs::create_dir_all(&state).unwrap();
        Self {
            root,
            workspace,
            state,
            _guard: guard,
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sbxn"));
        command
            .current_dir(&self.workspace)
            .env("SBXN_STATE_DIR", &self.state)
            .args(args)
            .stdin(Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn run_with_path(&self, args: &[&str], path: &Path) -> Output {
        self.command(args).env("PATH", path).output().unwrap()
    }

    fn run_with_path_env(&self, args: &[&str], path: &Path, envs: &[(&str, &str)]) -> Output {
        let mut command = self.command(args);
        command.env("PATH", path);
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().unwrap()
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "status: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        stdout(output),
        stderr(output)
    );
    stdout(output)
}

fn assert_failure(output: &Output) -> String {
    assert!(
        !output.status.success(),
        "expected failure\nstdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
    stderr(output)
}

#[test]
fn tools_list_shows_effective_versions_and_sources() {
    let env = TestEnv::new("list");
    fs::write(
        env.workspace.join(".tool-versions"),
        "# keep\nnode 22.0.0\npython 3.12\n",
    )
    .unwrap();
    let output = assert_success(&env.run(&["tools", "list"]));
    assert!(
        output.contains("tools:\n  node 22.0.0 — .tool-versions\n  python 3.12 — .tool-versions"),
        "{output}"
    );

    fs::write(
        env.workspace.join("mise.toml"),
        "# project\n[tools]\nnode = \"24\"\n",
    )
    .unwrap();
    let output = assert_success(&env.run(&["tools"]));
    assert!(output.contains("node 24 — mise.toml"), "{output}");
    assert!(output.contains("python 3.12 — .tool-versions"), "{output}");
    assert!(!output.contains("node 22.0.0"), "{output}");
}

#[test]
fn tools_list_empty_project_has_no_tools() {
    let env = TestEnv::new("empty");
    let output = assert_success(&env.run(&["tools", "list"]));
    assert!(output.starts_with("tools:\n  (none)\n"), "{output}");
}

#[test]
fn tools_add_and_remove_require_confirmation_and_preserve_comments() {
    let env = TestEnv::new("add-remove");
    let mise = env.workspace.join("mise.toml");
    fs::write(
        &mise,
        "# project comment\n[tools]\n# python comment\npython = \"3.12\" # inline\n\n[env]\nFOO = \"bar\"\n",
    )
    .unwrap();

    let output = assert_success(&env.run(&["tools", "add", "node@24"]));
    assert!(
        output.contains("add tool node = 24 to project (mise.toml)"),
        "{output}"
    );
    let updated = fs::read_to_string(&mise).unwrap();
    assert!(updated.contains("# project comment"), "{updated}");
    assert!(updated.contains("# python comment"), "{updated}");
    assert!(updated.contains("python = \"3.12\" # inline"), "{updated}");
    assert!(updated.contains("node = \"24\""), "{updated}");
    assert!(updated.contains("[env]\nFOO = \"bar\""), "{updated}");

    let output = assert_success(&env.run(&["tools", "add", "python@3.13"]));
    assert!(
        output.contains("add tool python = 3.13 to project (mise.toml)"),
        "{output}"
    );
    let updated = fs::read_to_string(&mise).unwrap();
    assert!(updated.contains("python = \"3.13\" # inline"), "{updated}");
    assert!(updated.contains("# python comment"), "{updated}");

    let error = assert_failure(&env.run(&["tools", "remove", "node"]));
    assert!(error.contains("confirmation required"), "{error}");
    assert!(error.contains("--noconfirm"), "{error}");
    assert!(fs::read_to_string(&mise).unwrap().contains("node = \"24\""));

    let output = assert_success(&env.run(&["tools", "remove", "node", "--noconfirm"]));
    assert!(
        output.contains("remove tool 'node' from project (mise.toml)"),
        "{output}"
    );
    let updated = fs::read_to_string(&mise).unwrap();
    assert!(!updated.contains("node ="), "{updated}");
    assert!(updated.contains("python = \"3.13\" # inline"), "{updated}");
    assert!(updated.contains("# project comment"), "{updated}");
    assert!(updated.contains("# python comment"), "{updated}");
    assert!(updated.contains("[env]\nFOO = \"bar\""), "{updated}");
}

#[test]
fn tools_remove_tool_versions_preserves_other_lines() {
    let env = TestEnv::new("remove-tool-versions");
    let tool_versions = env.workspace.join(".tool-versions");
    fs::write(&tool_versions, "# keep\r\nnode 22\r\npython 3.12 # pin\r\n").unwrap();
    let output = assert_success(&env.run(&["tools", "remove", "node", "--noconfirm"]));
    assert!(
        output.contains("remove tool 'node' from project (.tool-versions)"),
        "{output}"
    );
    assert_eq!(
        fs::read_to_string(&tool_versions).unwrap(),
        "# keep\r\npython 3.12 # pin\r\n"
    );
    assert!(!env.workspace.join("mise.toml").exists());
}

#[test]
fn tools_remove_package_warns_and_requires_confirmation() {
    let env = TestEnv::new("remove-package");
    let error =
        assert_failure(&env.run(&["tools", "remove", "apt:jq", "--layer", "base", "--package"]));
    assert!(error.contains("confirmation required"), "{error}");
    assert!(error.contains("degrade"), "{error}");
    assert!(error.contains("--noconfirm"), "{error}");
    assert!(!env.state.join("tools/base.toml").exists());

    let output = assert_success(&env.run(&[
        "tools",
        "remove",
        "apt:jq",
        "--layer",
        "base",
        "--package",
        "--noconfirm",
    ]));
    assert!(
        output.contains("warning: bootstrap packages are used"),
        "{output}"
    );
    assert!(output.contains("degrade"), "{output}");
    assert!(
        output.contains("remove package 'apt:jq' from base (base.toml)"),
        "{output}"
    );
    let base = fs::read_to_string(env.state.join("tools/base.toml")).unwrap();
    assert!(!base.contains("apt:jq"), "{base}");
    assert!(base.contains("apt:git"), "{base}");
    assert!(base.contains("apt:procps"), "{base}");
}

#[test]
fn tools_move_to_shared_layer_requires_confirmation() {
    let env = TestEnv::new("move-shared");
    assert_success(&env.run(&["tools", "add", "node@24"]));
    let mise = env.workspace.join("mise.toml");

    let error = assert_failure(&env.run(&["tools", "move", "node", "--to", "profile"]));
    assert!(error.contains("confirmation required"), "{error}");
    assert!(error.contains("affects every project"), "{error}");
    assert!(fs::read_to_string(&mise).unwrap().contains("node = \"24\""));
    assert!(!env.state.join("tools/profile.toml").exists());

    let output =
        assert_success(&env.run(&["tools", "move", "node", "--to", "profile", "--noconfirm"]));
    assert!(
        output.contains("warning: moving tool 'node' to profile affects every project"),
        "{output}"
    );
    assert!(
        output.contains("move tool 'node' from mise.toml to profile (profile.toml)"),
        "{output}"
    );
    assert!(!fs::read_to_string(&mise).unwrap().contains("node"));
    let profile = fs::read_to_string(env.state.join("tools/profile.toml")).unwrap();
    assert!(
        profile.contains("# Managed by sbxn: user profile layer"),
        "{profile}"
    );
    assert!(profile.contains("node = \"24\""), "{profile}");
}

#[test]
fn tools_move_within_project_needs_no_confirmation() {
    let env = TestEnv::new("move-project");
    let tool_versions = env.workspace.join(".tool-versions");
    fs::write(&tool_versions, "# keep\nnode 22.0.0\npython 3.12\n").unwrap();
    let output = assert_success(&env.run(&[
        "tools",
        "move",
        "node",
        "--from",
        "tool-versions",
        "--to",
        "project",
    ]));
    assert!(
        output.contains("move tool 'node' from .tool-versions to project (mise.toml)"),
        "{output}"
    );
    let tool_versions = fs::read_to_string(&tool_versions).unwrap();
    assert_eq!(tool_versions, "# keep\npython 3.12\n");
    let mise = fs::read_to_string(env.workspace.join("mise.toml")).unwrap();
    assert!(mise.contains("node = \"22.0.0\""), "{mise}");
}

#[test]
fn tools_add_detected_accepts_suggestions_without_writing_detection_state() {
    let env = TestEnv::new("detected");
    fs::write(env.workspace.join(".python-version"), "3.12.4\n").unwrap();
    fs::write(env.workspace.join("package.json"), "{}\n").unwrap();
    fs::write(
        env.workspace.join("mise.toml"),
        "# minimal\n[tools]\nnode = \"24\"\n",
    )
    .unwrap();

    let output = assert_success(&env.run(&["tools", "list"]));
    assert!(
        output.contains("python 3.12.4 — .python-version (version file, pins Python)"),
        "{output}"
    );
    assert!(!output.contains("node latest — package.json"), "{output}");

    let output = assert_success(&env.run(&["tools", "add", "--detected", "python"]));
    assert!(
        output.contains("add tool python = 3.12.4 to project (mise.toml)"),
        "{output}"
    );
    let mise = fs::read_to_string(env.workspace.join("mise.toml")).unwrap();
    assert!(mise.contains("# minimal"), "{mise}");
    assert!(mise.contains("node = \"24\""), "{mise}");
    assert!(mise.contains("python = \"3.12.4\""), "{mise}");

    let output = assert_success(&env.run(&["tools", "list"]));
    assert!(!output.contains("suggestions:"), "{output}");
    assert!(!env.state.join("projects").exists());

    let output = assert_success(&env.run(&["tools", "add", "--detected", "all"]));
    assert!(
        output.contains("no pending auto-detection suggestions"),
        "{output}"
    );
}

#[test]
fn manifest_suggestions_are_always_active_and_need_no_config() {
    let env = TestEnv::new("manifest-default");
    fs::write(env.workspace.join("package.json"), "{}\n").unwrap();
    let output = assert_success(&env.run(&["tools", "list"]));
    assert!(
        output.contains("node latest — package.json (manifest, declares a Node.js project)"),
        "{output}"
    );
    assert!(!env.state.join("config.json").exists());
}

#[test]
fn broken_detection_file_warns_but_does_not_fail_commands() {
    let env = TestEnv::new("broken-detect");
    fs::write(env.workspace.join("rust-toolchain.toml"), "not = [toml\n").unwrap();
    fs::write(env.workspace.join(".python-version"), "3.12.4\n").unwrap();
    let output = assert_success(&env.run(&["tools", "list"]));
    assert!(output.contains("warning: cannot detect rust"), "{output}");
    assert!(
        output.contains("python 3.12.4 — .python-version"),
        "{output}"
    );
    let empty_path = env.root.join("empty-path");
    fs::create_dir_all(&empty_path).unwrap();
    let status = assert_success(&env.run_with_path(&["status"], &empty_path));
    assert!(status.contains("warning: cannot detect rust"), "{status}");
}

#[test]
fn read_only_commands_do_not_write_state() {
    let env = TestEnv::new("read-only");
    let empty_path = env.root.join("empty-path");
    fs::create_dir_all(&empty_path).unwrap();
    fs::write(env.workspace.join("package.json"), "{}\n").unwrap();
    fs::write(env.workspace.join(".python-version"), "3.12.4\n").unwrap();

    assert_success(&env.run_with_path(&["tools", "list"], &empty_path));
    assert_success(&env.run_with_path(&["agents", "list"], &empty_path));
    assert_success(&env.run_with_path(&["status"], &empty_path));

    let entries: Vec<_> = fs::read_dir(&env.state).unwrap().collect();
    assert!(entries.is_empty(), "state dir must stay empty: {entries:?}");
    assert!(!env.workspace.join("mise.toml").exists());
}

#[test]
fn status_shows_pending_suggestion_counts() {
    let env = TestEnv::new("status-suggestions");
    let empty_path = env.root.join("empty-path");
    fs::create_dir_all(&empty_path).unwrap();
    fs::write(env.workspace.join("package.json"), "{}\n").unwrap();
    fs::write(env.workspace.join(".python-version"), "3.12.4\n").unwrap();

    let output = assert_success(&env.run_with_path(&["status"], &empty_path));
    assert!(
        output.contains("suggestions: 2 pending (run sbxn tools edit)"),
        "{output}"
    );
    assert!(!env.state.join("config.json").exists());
}

#[cfg(unix)]
fn write_fake_docker(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    fs::create_dir_all(dir).unwrap();
    let path = dir.join("docker");
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn status_reports_engine_unavailable_with_unknown_state() {
    let env = TestEnv::new("status-engine-down");
    let bin = env.root.join("bin");
    write_fake_docker(
        &bin,
        "if [ \"$1\" = \"info\" ]; then\n  echo \"Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?\" >&2\n  exit 1\nfi\necho \"unexpected docker invocation: $*\" >&2\nexit 2\n",
    );
    let output = assert_success(&env.run_with_path(&["status"], &bin));
    assert!(
        output.contains("docker: Docker Engine is unavailable — start Docker Desktop and retry"),
        "{output}"
    );
    assert!(
        output.contains("Cannot connect to the Docker daemon"),
        "{output}"
    );
    assert!(output.contains("image base: unknown"), "{output}");
    assert!(output.contains("image project: unknown"), "{output}");
    assert!(output.contains("containers: unknown"), "{output}");
    assert!(!output.contains("not built"), "{output}");
    assert!(
        output.contains("warning: base layer is missing:"),
        "{output}"
    );
}

#[cfg(unix)]
#[test]
fn status_reports_missing_docker_cli() {
    let env = TestEnv::new("status-cli-missing");
    let empty = env.root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let output = assert_success(&env.run_with_path(&["status"], &empty));
    assert!(
        output.contains("docker: Docker CLI is unavailable — install Docker and retry"),
        "{output}"
    );
    assert!(output.contains("image base: unknown"), "{output}");
    assert!(output.contains("containers: unknown"), "{output}");
}

#[cfg(unix)]
#[test]
fn status_with_ready_docker_reports_missing_images_and_container() {
    let env = TestEnv::new("status-ready");
    let bin = env.root.join("bin");
    write_fake_docker(
        &bin,
        "if [ \"$1\" = \"info\" ]; then\n  echo \"27.1.0\"\n  exit 0\nfi\nif [ \"$1\" = \"ps\" ]; then\n  exit 0\nfi\nif [ \"$1\" = \"image\" ]; then\n  echo \"Error response from daemon: No such image: demo\" >&2\n  exit 1\nfi\necho \"unexpected docker invocation: $*\" >&2\nexit 2\n",
    );
    let output = assert_success(&env.run_with_path(&["status"], &bin));
    assert!(output.contains("docker: ready (Engine 27.1.0)"), "{output}");
    assert!(
        output.contains("image base: sbxn-base:local (not built)"),
        "{output}"
    );
    assert!(output.contains("image project: sbxn-project-"), "{output}");
    assert!(output.contains("(not built)"), "{output}");
    assert!(output.contains("containers: none"), "{output}");
}

#[cfg(unix)]
#[test]
fn down_targets_only_the_selected_instance_and_all_targets_project_label() {
    let env = TestEnv::new("down-instances");
    let bin = env.root.join("bin");
    let log = env.root.join("docker.log");
    write_fake_docker(
        &bin,
        &format!(
            "echo \"$*\" >> \"{}\"\nif [ \"$1\" = \"info\" ]; then echo 27.1.0; exit 0; fi\nif [ \"$1\" = \"ps\" ]; then\n  printf 'sbxn-proj-alpha\\trunning\\talpha\\nsbxn-proj\\texited\\tdefault\\n'\n  exit 0\nfi\nif [ \"$1\" = \"rm\" ]; then exit 0; fi\nexit 2\n",
            log.display()
        ),
    );
    let project_id = project_id(&env);
    assert_success(&env.run_with_path(&["down", "-i", "alpha"], &bin));
    let logged = fs::read_to_string(&log).unwrap();
    assert!(
        logged
            .lines()
            .any(|line| line.trim() == format!("rm -f sbxn-{project_id}-alpha")),
        "{logged}"
    );
    assert!(
        !logged
            .lines()
            .any(|line| line.trim() == format!("rm -f sbxn-{project_id}")),
        "{logged}"
    );

    fs::remove_file(&log).unwrap();
    assert_success(&env.run_with_path(&["down", "--all"], &bin));
    let logged = fs::read_to_string(&log).unwrap();
    assert!(logged.contains("rm -f sbxn-proj-alpha"), "{logged}");
    assert!(logged.contains("rm -f sbxn-proj"), "{logged}");
}

#[cfg(unix)]
#[test]
fn invalid_instance_name_is_rejected_before_running_docker() {
    let env = TestEnv::new("bad-instance");
    let bin = env.root.join("bin");
    let log = env.root.join("docker.log");
    write_fake_docker(
        &bin,
        &format!("echo \"$*\" >> \"{}\"\nexit 2\n", log.display()),
    );
    let error = assert_failure(&env.run_with_path(&["down", "-i", "UPPER"], &bin));
    assert!(error.contains("invalid instance name"), "{error}");
    assert!(!log.exists());
}

#[cfg(unix)]
#[test]
fn status_lists_project_containers_from_docker_labels() {
    let env = TestEnv::new("status-containers");
    let bin = env.root.join("bin");
    write_fake_docker(
        &bin,
        "if [ \"$1\" = \"info\" ]; then echo 27.1.0; exit 0; fi\nif [ \"$1\" = \"image\" ]; then\n  echo \"Error response from daemon: No such image: demo\" >&2\n  exit 1\nfi\nif [ \"$1\" = \"ps\" ]; then\n  printf 'sbxn-proj-alpha\\trunning\\talpha\\nsbxn-proj\\texited\\tdefault\\n'\n  exit 0\nfi\nexit 2\n",
    );
    let output = assert_success(&env.run_with_path(&["status"], &bin));
    assert!(
        output.contains("container: sbxn-proj-alpha (instance alpha, running)"),
        "{output}"
    );
    assert!(
        output.contains("container: sbxn-proj (instance default, exited)"),
        "{output}"
    );
}

#[cfg(unix)]
fn write_reconcile_docker(dir: &Path) -> PathBuf {
    write_fake_docker(
        dir,
        r#"echo "$*" >> "$LOG"
case "$1" in
  info) echo 27.1.0; exit 0 ;;
  image) echo "Error response from daemon: No such image: demo" >&2; exit 1 ;;
  build) echo built; exit 0 ;;
  container)
    case "$4" in
      *sbxn.signature*)
        if [ -f "$SIG_FILE" ]; then
          sig=""
          IFS= read -r sig < "$SIG_FILE" || true
          if [ -n "$sig" ] && [ "$sig" != "MISSING" ]; then
            printf '%s\n' "$sig"
            exit 0
          fi
        fi
        echo "Error response from daemon: No such container" >&2
        exit 1 ;;
      *State.Running*)
        state=""
        if [ -f "$RUNNING_FILE" ]; then
          IFS= read -r state < "$RUNNING_FILE" || true
        fi
        if [ "$state" = "true" ]; then echo true; else echo false; fi
        exit 0 ;;
    esac ;;
  run)
    if [ -f "$RUN_EXIT_FILE" ]; then
      code=""
      IFS= read -r code < "$RUN_EXIT_FILE" || true
      if [ -n "$code" ]; then
        echo "run error" >&2
        exit "$code"
      fi
    fi
    exit 0 ;;
  start) exit 0 ;;
  rm) exit 0 ;;
  logs) exit 0 ;;
  exec)
    echo "exec-ran" >&2
    exit 42 ;;
esac
echo "unexpected docker invocation: $*" >&2
exit 2
"#,
    )
}

#[cfg(unix)]
struct ReconcileHarness {
    bin: PathBuf,
    log: PathBuf,
    sig: PathBuf,
    running: PathBuf,
    run_exit: PathBuf,
}

#[cfg(unix)]
impl ReconcileHarness {
    fn new(env: &TestEnv) -> Self {
        let bin = env.root.join("bin");
        write_reconcile_docker(&bin);
        let harness = Self {
            bin,
            log: env.root.join("docker.log"),
            sig: env.root.join("sig"),
            running: env.root.join("running"),
            run_exit: env.root.join("run_exit"),
        };
        fs::write(&harness.running, "true\n").unwrap();
        harness
    }

    fn run(&self, env: &TestEnv, args: &[&str]) -> Output {
        env.run_with_path_env(
            args,
            &self.bin,
            &[
                ("LOG", self.log.to_str().unwrap()),
                ("SIG_FILE", self.sig.to_str().unwrap()),
                ("RUNNING_FILE", self.running.to_str().unwrap()),
                ("RUN_EXIT_FILE", self.run_exit.to_str().unwrap()),
            ],
        )
    }

    fn reset_log(&self) {
        let _ = fs::remove_file(&self.log);
    }

    fn log_text(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

#[cfg(unix)]
fn extract_signature(log: &str) -> String {
    let marker = "sbxn.signature=";
    let start = log.find(marker).expect("missing signature label") + marker.len();
    log[start..]
        .split_whitespace()
        .next()
        .expect("missing signature value")
        .to_string()
}

#[cfg(unix)]
#[test]
fn up_creates_instance_container_with_shared_mounts_and_labels() {
    let env = TestEnv::new("up-create");
    let harness = ReconcileHarness::new(&env);
    fs::write(&harness.sig, "MISSING\n").unwrap();
    let project_id = project_id(&env);
    let output = assert_success(&harness.run(&env, &["up", "-i", "alpha"]));
    assert!(output.contains("ready: instance=alpha"), "{output}");
    let log = harness.log_text();
    let run_line = log
        .lines()
        .find(|line| line.starts_with("run "))
        .expect("docker run not invoked");
    assert!(
        run_line.contains(&format!("--name sbxn-{project_id}-alpha")),
        "{run_line}"
    );
    assert!(run_line.contains("--restart unless-stopped"), "{run_line}");
    assert!(
        run_line.contains(&format!("--label sbxn.project={project_id}")),
        "{run_line}"
    );
    assert!(
        run_line.contains("--label sbxn.instance=alpha"),
        "{run_line}"
    );
    assert!(run_line.contains("--label sbxn.signature="), "{run_line}");
    assert!(
        run_line.contains(&format!(
            "type=bind,source={},target=/workspace",
            env.workspace.display()
        )),
        "{run_line}"
    );
    assert!(
        run_line.contains(&format!(
            "type=bind,source={},target=/agent-state",
            env.state
                .join("projects")
                .join(&project_id)
                .join("agent-state")
                .display()
        )),
        "{run_line}"
    );
    assert!(!run_line.contains("sbxn.kind="), "{run_line}");
    assert!(!env.state.join("build").exists());
    assert!(env.state.join("run/locks").is_dir());
}

#[cfg(unix)]
#[test]
fn reconcile_reuses_running_and_restarts_stopped_or_recreates_stale_instance() {
    let env = TestEnv::new("reconcile-idempotent");
    let harness = ReconcileHarness::new(&env);
    fs::write(&harness.sig, "MISSING\n").unwrap();
    let project_id = project_id(&env);
    assert_success(&harness.run(&env, &["up", "-i", "alpha"]));
    let signature = extract_signature(&harness.log_text());
    fs::write(&harness.sig, format!("{signature}\n")).unwrap();

    harness.reset_log();
    assert_success(&harness.run(&env, &["up", "-i", "alpha"]));
    let log = harness.log_text();
    assert!(!log.lines().any(|line| line.starts_with("run ")), "{log}");
    assert!(!log.lines().any(|line| line.starts_with("start ")), "{log}");
    assert!(!log.lines().any(|line| line.starts_with("rm ")), "{log}");

    fs::write(&harness.running, "false\n").unwrap();
    harness.reset_log();
    assert_success(&harness.run(&env, &["up", "-i", "alpha"]));
    let log = harness.log_text();
    assert!(
        log.lines()
            .any(|line| line == format!("start sbxn-{project_id}-alpha")),
        "{log}"
    );
    assert!(!log.lines().any(|line| line.starts_with("run ")), "{log}");

    fs::write(&harness.running, "true\n").unwrap();
    fs::write(&harness.sig, "outdated\n").unwrap();
    harness.reset_log();
    assert_success(&harness.run(&env, &["up", "-i", "alpha"]));
    let log = harness.log_text();
    assert!(
        log.lines()
            .any(|line| line == format!("rm -f sbxn-{project_id}-alpha")),
        "{log}"
    );
    assert!(
        log.lines().any(|line| line.starts_with("run ")
            && line.contains(&format!("--name sbxn-{project_id}-alpha"))),
        "{log}"
    );
}

#[cfg(unix)]
#[test]
fn docker_run_failure_and_exec_failure_are_reported_without_state_corruption() {
    let env = TestEnv::new("docker-failures");
    let harness = ReconcileHarness::new(&env);
    fs::write(&harness.sig, "MISSING\n").unwrap();
    fs::write(&harness.run_exit, "1\n").unwrap();
    let error = assert_failure(&harness.run(&env, &["up", "-i", "alpha"]));
    assert!(error.contains("docker run failed"), "{error}");
    assert!(harness
        .log_text()
        .lines()
        .any(|line| line.starts_with("run ")));

    fs::remove_file(&harness.run_exit).unwrap();
    fs::write(&harness.sig, "MISSING\n").unwrap();
    let project_id = project_id(&env);
    assert_success(&harness.run(&env, &["up", "-i", "alpha"]));
    let signature = extract_signature(&harness.log_text());
    fs::write(&harness.sig, format!("{signature}\n")).unwrap();
    harness.reset_log();
    let output = harness.run(&env, &["-i", "alpha", "echo", "hi"]);
    assert_eq!(output.status.code(), Some(42));
    let log = harness.log_text();
    let exec_invocations = log.lines().filter(|line| line.starts_with("exec ")).count();
    assert_eq!(exec_invocations, 1, "{log}");
    assert!(log.contains(&format!("sbxn-{project_id}-alpha")), "{log}");
}

#[cfg(unix)]
#[test]
fn sbxn_instance_env_fallback_targets_matching_container() {
    let env = TestEnv::new("env-instance");
    let bin = env.root.join("bin");
    let log = env.root.join("docker.log");
    write_fake_docker(
        &bin,
        &format!(
            "echo \"$*\" >> \"{}\"\nif [ \"$1\" = \"info\" ]; then echo 27.1.0; exit 0; fi\nif [ \"$1\" = \"rm\" ]; then exit 0; fi\nexit 2\n",
            log.display()
        ),
    );
    let project_id = project_id(&env);
    assert_success(&env.run_with_path_env(&["down"], &bin, &[("SBXN_INSTANCE", "beta")]));
    let logged = fs::read_to_string(&log).unwrap();
    assert!(
        logged
            .lines()
            .any(|line| line == format!("rm -f sbxn-{project_id}-beta")),
        "{logged}"
    );
}

#[cfg(unix)]
#[test]
fn engine_failure_does_not_touch_state_for_up_or_down() {
    let env = TestEnv::new("engine-down-state");
    let empty = env.root.join("empty-path");
    fs::create_dir_all(&empty).unwrap();
    let error = assert_failure(&env.run_with_path(&["up"], &empty));
    assert!(error.contains("Docker CLI is unavailable"), "{error}");
    assert!(fs::read_dir(&env.state).unwrap().next().is_none());
    let error = assert_failure(&env.run_with_path(&["down"], &empty));
    assert!(error.contains("Docker CLI is unavailable"), "{error}");
    assert!(fs::read_dir(&env.state).unwrap().next().is_none());
}

fn project_id(env: &TestEnv) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_sbxn"))
        .current_dir(&env.workspace)
        .env("SBXN_STATE_DIR", &env.state)
        .args(["status"])
        .env("PATH", env.root.join("missing-path"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = stdout(&output);
    text.lines()
        .find_map(|line| line.strip_prefix("project-id: "))
        .unwrap()
        .to_string()
}
