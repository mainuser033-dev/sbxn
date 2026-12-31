use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, SbxnError};
use crate::paths;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum KbBinding {
    #[default]
    Inherit,
    Bound {
        path: PathBuf,
    },
    Disabled,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default)]
    pub workspace: Option<PathBuf>,
    #[serde(default)]
    pub kb: KbBinding,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub kb_default: Option<PathBuf>,
    #[serde(default)]
    pub agents: Vec<String>,
    #[serde(default)]
    pub projects: BTreeMap<String, ProjectConfig>,
}

fn default_version() -> u32 {
    1
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            kb_default: None,
            agents: Vec::new(),
            projects: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load(state_dir: &Path) -> Result<Self> {
        let path = state_dir.join("config.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| SbxnError::new(format!("cannot read {}: {e}", path.display())))?;
        let config: Config = serde_json::from_str(&raw)
            .map_err(|e| SbxnError::new(format!("cannot parse {}: {e}", path.display())))?;
        if config.version != 1 {
            return Err(SbxnError::new(format!(
                "unsupported sbxn state version {} in {}",
                config.version,
                path.display()
            )));
        }
        Ok(config)
    }

    pub fn save(&self, state_dir: &Path) -> Result<()> {
        paths::ensure_dir(state_dir)?;
        let path = state_dir.join("config.json");
        let tmp = state_dir.join("config.json.tmp");
        let raw = serde_json::to_string_pretty(self)?;
        fs::write(&tmp, format!("{raw}\n"))
            .map_err(|e| SbxnError::new(format!("cannot write {}: {e}", tmp.display())))?;
        fs::rename(&tmp, &path)
            .map_err(|e| SbxnError::new(format!("cannot replace {}: {e}", path.display())))?;
        Ok(())
    }

    pub fn project_mut(&mut self, project_id: &str, workspace: &Path) -> &mut ProjectConfig {
        let entry = self.projects.entry(project_id.to_string()).or_default();
        entry.workspace = Some(workspace.to_path_buf());
        entry
    }

    pub fn project(&self, project_id: &str) -> Option<&ProjectConfig> {
        self.projects.get(project_id)
    }

    pub fn resolve_kb(&self, project_id: &str) -> Option<PathBuf> {
        match self.project(project_id).map(|p| &p.kb) {
            Some(KbBinding::Disabled) => None,
            Some(KbBinding::Bound { path }) => Some(path.clone()),
            Some(KbBinding::Inherit) | None => self.kb_default.clone(),
        }
    }
}

pub fn validate_kb(path: &Path) -> Result<PathBuf> {
    let canonical = fs::canonicalize(path).map_err(|e| {
        SbxnError::new(format!(
            "cannot resolve knowledge base {}: {e}",
            path.display()
        ))
    })?;
    if !canonical.is_dir() {
        return Err(SbxnError::new(format!(
            "knowledge base is not a directory: {}",
            canonical.display()
        )));
    }
    let core = canonical.join("agent-memory").join("00-core.md");
    if !core.is_file() {
        return Err(SbxnError::new(format!(
            "{} does not look like a knowledge base: missing {}",
            canonical.display(),
            core.display()
        )));
    }
    Ok(paths::strip_verbatim_prefix(canonical))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sbxn-cfg-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn kb_binding_resolution_and_roundtrip() {
        let state = temp_dir("state");
        let mut config = Config {
            kb_default: Some(PathBuf::from("/kb/default")),
            ..Config::default()
        };
        assert_eq!(config.resolve_kb("p1"), Some(PathBuf::from("/kb/default")));
        config.project_mut("p1", Path::new("/work/p1")).kb = KbBinding::Disabled;
        assert_eq!(config.resolve_kb("p1"), None);
        config.project_mut("p1", Path::new("/work/p1")).kb = KbBinding::Bound {
            path: PathBuf::from("/kb/project"),
        };
        assert_eq!(config.resolve_kb("p1"), Some(PathBuf::from("/kb/project")));
        config.save(&state).unwrap();
        let loaded = Config::load(&state).unwrap();
        assert_eq!(loaded.kb_default, config.kb_default);
        assert_eq!(loaded.resolve_kb("p1"), Some(PathBuf::from("/kb/project")));
        assert_eq!(loaded.resolve_kb("p2"), Some(PathBuf::from("/kb/default")));
        let _ = fs::remove_dir_all(&state);
    }

    #[test]
    fn validate_kb_requires_core_file() {
        let dir = temp_dir("kb");
        assert!(validate_kb(&dir).is_err());
        fs::create_dir_all(dir.join("agent-memory")).unwrap();
        fs::write(dir.join("agent-memory/00-core.md"), "core").unwrap();
        assert!(validate_kb(&dir).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }
}
