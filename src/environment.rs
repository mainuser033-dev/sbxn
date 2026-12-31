use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::agents::AgentRegistration;
use crate::error::{Result, SbxnError};
use crate::paths;

pub const MISE_VERSION: &str = "2026.12.21";
pub const BASE_IMAGE: &str = "ubuntu:24.04";
pub const BASE_TAG: &str = "sbxn-base:local";
pub const AGENTS_TAG: &str = "sbxn-agents:local";

const DEFAULT_BASE_TOML: &str = r#"# Managed by sbxn: base layer (system mise config baked into the base image).
# Edit through sbxn tools; changes rebuild the base image.

[tools]

[bootstrap.packages]
"apt:git" = "latest"
"apt:curl" = "latest"
"apt:ca-certificates" = "latest"
"apt:ripgrep" = "latest"
"apt:jq" = "latest"
"apt:fd-find" = "latest"
"apt:unzip" = "latest"
"apt:tar" = "latest"
"apt:xz-utils" = "latest"
"apt:procps" = "latest"
"#;

const DEFAULT_PROFILE_TOML: &str = r#"# Managed by sbxn: user profile layer (global mise config).
# This layer is merged into every project unless overridden by project mise.toml.

[tools]
"#;

const ENTRYPOINT_SH: &str = include_str!("../assets/entrypoint.sh");
const LINK_MISE_TOOLS_SH: &str = include_str!("../assets/link-mise-tools.sh");

pub fn project_tag(project_id: &str) -> String {
    format!("sbxn-project-{project_id}:local")
}

pub struct LayerFiles {
    pub base: PathBuf,
    pub profile: PathBuf,
    pub project_mise: PathBuf,
    pub project_lock: PathBuf,
    pub project_tool_versions: PathBuf,
}

impl LayerFiles {
    pub fn new(state_dir: &Path, workspace: &Path) -> Self {
        Self {
            base: state_dir.join("tools").join("base.toml"),
            profile: state_dir.join("tools").join("profile.toml"),
            project_mise: workspace.join("mise.toml"),
            project_lock: workspace.join("mise.lock"),
            project_tool_versions: workspace.join(".tool-versions"),
        }
    }

    pub fn ensure_defaults(&self) -> Result<()> {
        ensure_file(&self.base, DEFAULT_BASE_TOML)?;
        ensure_file(&self.profile, DEFAULT_PROFILE_TOML)?;
        Ok(())
    }
}

fn ensure_file(path: &Path, default_content: &str) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        paths::ensure_dir(parent)?;
    }
    fs::write(path, default_content)
        .map_err(|e| SbxnError::new(format!("cannot write {}: {e}", path.display())))
}

pub fn sha256_hex(parts: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn read_optional(path: &Path) -> Result<(bool, Vec<u8>)> {
    match fs::read(path) {
        Ok(bytes) => Ok((true, bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((false, Vec::new())),
        Err(e) => Err(SbxnError::new(format!(
            "cannot read {}: {e}",
            path.display()
        ))),
    }
}

fn reset_dir(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_dir_all(path)
            .map_err(|e| SbxnError::new(format!("cannot clean {}: {e}", path.display())))?;
    }
    paths::ensure_dir(path)
}

pub fn base_dockerfile() -> String {
    format!(
        r#"# syntax=docker/dockerfile:1
FROM {BASE_IMAGE}

ARG MISE_VERSION={MISE_VERSION}
ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8 \
    MISE_DATA_DIR=/opt/mise \
    MISE_CACHE_DIR=/tmp/mise-cache \
    MISE_STATE_DIR=/opt/mise/state \
    MISE_YES=1

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

RUN curl -fsSL https://mise.run | MISE_VERSION=v${{MISE_VERSION}} MISE_INSTALL_PATH=/usr/local/bin/mise sh \
    && /usr/local/bin/mise --version

COPY base.toml /etc/mise/config.toml
COPY link-mise-tools.sh /usr/local/bin/sbxn-link-mise-tools
COPY entrypoint.sh /usr/local/bin/sbxn-entrypoint

RUN chmod +x /usr/local/bin/sbxn-link-mise-tools /usr/local/bin/sbxn-entrypoint \
    && chmod 644 /etc/mise/config.toml \
    && mise trust /etc/mise/config.toml \
    && mise install \
    && mise bootstrap packages apply --yes --update \
    && sbxn-link-mise-tools \
    && rm -rf /tmp/mise-cache \
    && groupadd --gid 1001 sbxn \
    && useradd --uid 1001 --gid 1001 --home-dir /agent-state --shell /bin/bash sbxn \
    && mkdir -p /agent-state /workspace /opt/sbxn/agents \
    && chown sbxn:sbxn /agent-state /workspace

WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/sbxn-entrypoint"]
CMD ["sleep", "infinity"]
"#
    )
}

pub struct ImageBuild {
    pub dir: PathBuf,
    pub dockerfile: PathBuf,
    pub tag: String,
    pub fingerprint: String,
}

pub fn prepare_base_build(state_dir: &Path, layers: &LayerFiles) -> Result<ImageBuild> {
    layers.ensure_defaults()?;
    let (_, base_toml) = read_optional(&layers.base)?;
    let dockerfile = base_dockerfile();
    let fingerprint = sha256_hex(&[
        b"sbxn-base-v1",
        MISE_VERSION.as_bytes(),
        dockerfile.as_bytes(),
        ENTRYPOINT_SH.as_bytes(),
        LINK_MISE_TOOLS_SH.as_bytes(),
        &base_toml,
    ]);

    let dir = state_dir.join("build").join("base");
    reset_dir(&dir)?;
    fs::write(dir.join("Dockerfile"), &dockerfile)?;
    fs::write(dir.join("base.toml"), &base_toml)?;
    fs::write(dir.join("entrypoint.sh"), ENTRYPOINT_SH)?;
    fs::write(dir.join("link-mise-tools.sh"), LINK_MISE_TOOLS_SH)?;

    Ok(ImageBuild {
        dockerfile: dir.join("Dockerfile"),
        dir,
        tag: BASE_TAG.to_string(),
        fingerprint,
    })
}

pub fn agent_dockerfile(selected: &[&'static AgentRegistration]) -> String {
    let mut out = format!("FROM {BASE_TAG}\n\n");
    for agent in selected {
        let id = agent.info.id;
        let fragment = agent.module.install_dockerfile().trim_end();
        out.push_str(fragment);
        out.push_str("\n\n");
        out.push_str(&format!(
            "COPY agents/{id}/deploy.sh /opt/sbxn/agents/{id}/deploy.sh\n"
        ));
        out.push_str(&format!("RUN chmod +x /opt/sbxn/agents/{id}/deploy.sh\n\n"));
    }
    out
}

pub fn prepare_agent_build(
    state_dir: &Path,
    base_fingerprint: &str,
    selected: &[&'static AgentRegistration],
) -> Result<Option<ImageBuild>> {
    if selected.is_empty() {
        return Ok(None);
    }
    let dockerfile = agent_dockerfile(selected);
    let mut hash_parts: Vec<Vec<u8>> = vec![
        b"sbxn-agents-v1".to_vec(),
        base_fingerprint.as_bytes().to_vec(),
    ];
    let dir = state_dir.join("build").join("agents");
    reset_dir(&dir)?;

    for agent in selected {
        let id = agent.info.id;
        let fragment = agent.module.install_dockerfile();
        let deploy = agent.module.deploy_script();
        hash_parts.push(id.as_bytes().to_vec());
        hash_parts.push(fragment.as_bytes().to_vec());
        hash_parts.push(deploy.as_bytes().to_vec());

        let agent_dir = dir.join("agents").join(id);
        paths::ensure_dir(&agent_dir)?;
        fs::write(agent_dir.join("deploy.sh"), deploy)?;
    }
    let refs: Vec<&[u8]> = hash_parts.iter().map(|v| v.as_slice()).collect();
    let fingerprint = sha256_hex(&refs);

    fs::write(dir.join("Dockerfile"), &dockerfile)?;
    Ok(Some(ImageBuild {
        dockerfile: dir.join("Dockerfile"),
        dir,
        tag: AGENTS_TAG.to_string(),
        fingerprint,
    }))
}

pub fn project_dockerfile(parent_tag: &str, has_project_files: bool) -> String {
    let mut out = format!("FROM {parent_tag}\n\n");
    out.push_str("COPY profile.toml /root/.config/mise/config.toml\n");
    if has_project_files {
        out.push_str("COPY project/ /build/project/\n");
    }
    out.push_str(
        r#"
RUN mkdir -p /build/project /root/.config/mise \
    && for f in /etc/mise/config.toml /root/.config/mise/config.toml /build/project/mise.toml /build/project/.tool-versions; do \
         if [ -e "$f" ]; then mise trust "$f" || true; fi; \
       done
WORKDIR /build/project
RUN mise install \
    && mise bootstrap packages apply --yes --update \
    && sbxn-link-mise-tools \
    && rm -rf /build/project /tmp/mise-cache
WORKDIR /workspace
USER sbxn
"#,
    );
    out
}

pub struct ProjectBuildInfo {
    pub build: ImageBuild,
}

pub fn prepare_project_build(
    state_dir: &Path,
    project_id: &str,
    parent_tag: &str,
    parent_fingerprint: &str,
    layers: &LayerFiles,
) -> Result<ProjectBuildInfo> {
    let (_, profile_toml) = read_optional(&layers.profile)?;
    let (has_mise, project_mise) = read_optional(&layers.project_mise)?;
    let (has_lock, project_lock) = read_optional(&layers.project_lock)?;
    let (has_tool_versions, project_tool_versions) = read_optional(&layers.project_tool_versions)?;
    let has_project_files = has_mise || has_lock || has_tool_versions;

    let dockerfile = project_dockerfile(parent_tag, has_project_files);
    let fingerprint = sha256_hex(&[
        b"sbxn-project-v1",
        parent_fingerprint.as_bytes(),
        &profile_toml,
        &[has_mise as u8],
        &project_mise,
        &[has_lock as u8],
        &project_lock,
        &[has_tool_versions as u8],
        &project_tool_versions,
    ]);

    let dir = state_dir.join("build").join("project");
    reset_dir(&dir)?;
    fs::write(dir.join("Dockerfile"), &dockerfile)?;
    fs::write(dir.join("profile.toml"), &profile_toml)?;
    if has_project_files {
        let project_dir = dir.join("project");
        paths::ensure_dir(&project_dir)?;
        if has_mise {
            fs::write(project_dir.join("mise.toml"), &project_mise)?;
        }
        if has_lock {
            fs::write(project_dir.join("mise.lock"), &project_lock)?;
        }
        if has_tool_versions {
            fs::write(project_dir.join(".tool-versions"), &project_tool_versions)?;
        }
    }

    Ok(ProjectBuildInfo {
        build: ImageBuild {
            dockerfile: dir.join("Dockerfile"),
            dir,
            tag: project_tag(project_id),
            fingerprint,
        },
    })
}

#[derive(Debug, Clone, Default)]
pub struct LayerSummary {
    pub name: String,
    pub path: PathBuf,
    pub exists: bool,
    pub tools: BTreeMap<String, String>,
    pub packages: BTreeMap<String, String>,
}

impl LayerSummary {
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty() && self.packages.is_empty()
    }
}

pub fn summarize_layer(name: &str, path: &Path) -> Result<LayerSummary> {
    let mut summary = LayerSummary {
        name: name.to_string(),
        path: path.to_path_buf(),
        ..LayerSummary::default()
    };
    if !path.is_file() {
        return Ok(summary);
    }
    summary.exists = true;
    let raw = fs::read_to_string(path)
        .map_err(|e| SbxnError::new(format!("cannot read {}: {e}", path.display())))?;
    let value: toml::Value = toml::from_str(&raw)
        .map_err(|e| SbxnError::new(format!("cannot parse {}: {e}", path.display())))?;
    if let Some(tools) = value.get("tools").and_then(|v| v.as_table()) {
        for (key, val) in tools {
            summary.tools.insert(key.clone(), display_toml_value(val));
        }
    }
    if let Some(packages) = value
        .get("bootstrap")
        .and_then(|v| v.get("packages"))
        .and_then(|v| v.as_table())
    {
        for (key, val) in packages {
            summary
                .packages
                .insert(key.clone(), display_toml_value(val));
        }
    }
    Ok(summary)
}

fn display_toml_value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn layer_summaries(layers: &LayerFiles) -> Result<Vec<LayerSummary>> {
    Ok(vec![
        summarize_layer("base", &layers.base)?,
        summarize_layer("profile", &layers.profile)?,
        summarize_layer("project", &layers.project_mise)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_state(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sbxn-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn project_fingerprint_changes_with_profile_and_project_files() {
        let state = temp_state("fp");
        let workspace = state.join("ws");
        fs::create_dir_all(&workspace).unwrap();
        let layers = LayerFiles::new(&state, &workspace);
        layers.ensure_defaults().unwrap();
        let first = prepare_project_build(&state, "pid", BASE_TAG, "parent", &layers)
            .unwrap()
            .build
            .fingerprint;
        let second = prepare_project_build(&state, "pid", BASE_TAG, "parent", &layers)
            .unwrap()
            .build
            .fingerprint;
        assert_eq!(first, second);

        fs::write(workspace.join("mise.toml"), "[tools]\nnode = \"24\"\n").unwrap();
        let third = prepare_project_build(&state, "pid", BASE_TAG, "parent", &layers)
            .unwrap()
            .build
            .fingerprint;
        assert_ne!(first, third);

        fs::write(&layers.profile, "[tools]\npython = \"3.13\"\n").unwrap();
        let fourth = prepare_project_build(&state, "pid", BASE_TAG, "parent", &layers)
            .unwrap()
            .build
            .fingerprint;
        assert_ne!(third, fourth);

        let _ = fs::remove_dir_all(&state);
    }

    #[test]
    fn project_dockerfile_respects_merge_order_and_user() {
        let dockerfile = project_dockerfile(AGENTS_TAG, true);
        assert!(dockerfile.contains("FROM sbxn-agents:local"));
        assert!(dockerfile.contains("/root/.config/mise/config.toml"));
        assert!(dockerfile.contains("mise install"));
        assert!(dockerfile.contains("USER sbxn"));
        assert!(project_dockerfile(BASE_TAG, false)
            .find("COPY project/")
            .is_none());
    }

    #[test]
    fn layer_summary_reads_tools_and_packages() {
        let state = temp_state("summary");
        let path = state.join("mise.toml");
        fs::write(
            &path,
            "[tools]\nnode = \"24\"\n[bootstrap.packages]\n\"apt:git\" = \"latest\"\n",
        )
        .unwrap();
        let summary = summarize_layer("project", &path).unwrap();
        assert_eq!(summary.tools.get("node").map(String::as_str), Some("24"));
        assert_eq!(
            summary.packages.get("apt:git").map(String::as_str),
            Some("latest")
        );
        let _ = fs::remove_dir_all(&state);
    }
}
