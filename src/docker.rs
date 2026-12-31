use std::ffi::OsString;
use std::process::{Command, Output, Stdio};

use crate::error::{Result, SbxnError};

fn docker_command() -> Command {
    Command::new("docker")
}

fn run_capture(args: &[OsString]) -> Result<Output> {
    let output = docker_command()
        .args(args)
        .output()
        .map_err(|e| SbxnError::new(format!("failed to run docker: {e}")))?;
    Ok(output)
}

fn output_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

pub fn ensure_available() -> Result<()> {
    let output = docker_command().arg("--version").output().map_err(|_| {
        SbxnError::new("Docker CLI was not found in PATH; sbxn requires Docker CLI for reconcile")
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(SbxnError::new(format!(
            "docker --version failed: {}",
            stderr.trim()
        )));
    }
    Ok(())
}

pub fn build_image(
    context_dir: &std::path::Path,
    dockerfile: &std::path::Path,
    tag: &str,
    fingerprint: &str,
    kind: &str,
) -> Result<()> {
    let mut cmd = docker_command();
    cmd.arg("build")
        .arg("--label")
        .arg(format!("sbxn.fingerprint={fingerprint}"))
        .arg("--label")
        .arg(format!("sbxn.kind={kind}"))
        .arg("-f")
        .arg(dockerfile)
        .arg("-t")
        .arg(tag)
        .arg(context_dir);
    let status = cmd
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

pub fn image_fingerprint(tag: &str) -> Result<Option<String>> {
    let output = run_capture(&[
        OsString::from("image"),
        OsString::from("inspect"),
        OsString::from("--format"),
        OsString::from("{{index .Config.Labels \"sbxn.fingerprint\"}}"),
        OsString::from(tag),
    ])?;
    if !output.status.success() {
        return Ok(None);
    }
    let value = output_text(&output);
    if value.is_empty() || value == "<no value>" {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

pub fn container_fingerprint(name: &str) -> Result<Option<String>> {
    let output = run_capture(&[
        OsString::from("container"),
        OsString::from("inspect"),
        OsString::from("--format"),
        OsString::from("{{index .Config.Labels \"sbxn.signature\"}}"),
        OsString::from(name),
    ])?;
    if !output.status.success() {
        return Ok(None);
    }
    let value = output_text(&output);
    if value.is_empty() || value == "<no value>" {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

pub fn container_running(name: &str) -> Result<bool> {
    let output = run_capture(&[
        OsString::from("container"),
        OsString::from("inspect"),
        OsString::from("--format"),
        OsString::from("{{.State.Running}}"),
        OsString::from(name),
    ])?;
    Ok(output.status.success() && output_text(&output) == "true")
}

pub fn read_container_logs(name: &str) -> String {
    match run_capture(&[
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

pub fn remove_container(name: &str) -> Result<()> {
    let output = run_capture(&[
        OsString::from("rm"),
        OsString::from("-f"),
        OsString::from(name),
    ])?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.contains("No such container") {
            return Err(SbxnError::new(format!(
                "docker rm -f {name} failed: {}",
                stderr.trim()
            )));
        }
    }
    Ok(())
}

pub fn start_container(name: &str) -> Result<()> {
    let output = run_capture(&[OsString::from("start"), OsString::from(name)])?;
    if !output.status.success() {
        return Err(SbxnError::new(format!(
            "docker start {name} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

pub fn run_container(args: &[OsString]) -> Result<()> {
    let output = run_capture(args)?;
    if !output.status.success() {
        return Err(SbxnError::new(format!(
            "docker run failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}

pub fn exec_container(args: &[OsString]) -> Result<i32> {
    let status = docker_command()
        .arg("exec")
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| SbxnError::new(format!("failed to run docker exec: {e}")))?;
    Ok(status.code().unwrap_or(1))
}
