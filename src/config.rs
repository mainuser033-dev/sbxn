use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::{Result, SbxnError};
use crate::paths;

static CONFIG_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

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
        let counter = CONFIG_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = state_dir.join(format!(".config.json.{}-{counter}.tmp", std::process::id()));
        let raw = serde_json::to_string_pretty(self)?;
        if let Err(error) = fs::write(&tmp, format!("{raw}\n")) {
            let _ = fs::remove_file(&tmp);
            return Err(SbxnError::new(format!(
                "cannot write {}: {error}",
                tmp.display()
            )));
        }
        if let Err(error) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(SbxnError::new(format!(
                "cannot replace {}: {error}",
                path.display()
            )));
        }
        Ok(())
    }

    pub fn update<F>(state_dir: &Path, mutate: F) -> Result<Self>
    where
        F: FnOnce(&mut Self) -> Result<()>,
    {
        let lock_path = state_dir.join("run").join("locks").join("config.lock");
        let _lock = paths::lock_file(&lock_path)?;
        let mut config = Self::load(state_dir)?;
        mutate(&mut config)?;
        config.save(state_dir)?;
        Ok(config)
    }

    pub fn project_mut(&mut self, project_id: &str) -> &mut ProjectConfig {
        self.projects.entry(project_id.to_string()).or_default()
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
        let dir = std::env::temp_dir().join(format!(
            "sbxn-cfg-{name}-{}-{}",
            std::process::id(),
            CONFIG_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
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
        config.project_mut("p1").kb = KbBinding::Disabled;
        assert_eq!(config.resolve_kb("p1"), None);
        config.project_mut("p1").kb = KbBinding::Bound {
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
    fn save_ignores_legacy_fields_and_leaves_no_temp_files() {
        let state = temp_dir("legacy");
        fs::write(
            state.join("config.json"),
            r#"{"version":1,"manifest_detection":false,"projects":{"p1":{"workspace":"/old","kb":{"mode":"disabled"}}}}"#,
        )
        .unwrap();
        let loaded = Config::load(&state).unwrap();
        assert!(matches!(
            loaded.project("p1").map(|p| &p.kb),
            Some(KbBinding::Disabled)
        ));
        loaded.save(&state).unwrap();
        let files: Vec<String> = fs::read_dir(&state)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, vec!["config.json".to_string()]);
        let saved = fs::read_to_string(state.join("config.json")).unwrap();
        assert!(!saved.contains("workspace"));
        assert!(!saved.contains("manifest_detection"));
        let _ = fs::remove_dir_all(&state);
    }

    #[test]
    fn update_serializes_read_modify_write() {
        let state = temp_dir("update");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut handles = Vec::new();
        for key in ["thread-a", "thread-b"] {
            let state = state.clone();
            let barrier = std::sync::Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                Config::update(&state, |config| {
                    config.project_mut(key).kb = KbBinding::Disabled;
                    Ok(())
                })
                .unwrap();
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        let config = Config::load(&state).unwrap();
        assert!(config.projects.contains_key("thread-a"));
        assert!(config.projects.contains_key("thread-b"));
        let files: Vec<String> = fs::read_dir(&state)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(files.contains(&"config.json".to_string()), "{files:?}");
        assert!(
            !files.iter().any(|name| name.ends_with(".tmp")),
            "{files:?}"
        );
        assert!(state.join("run/locks/config.lock").is_file());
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
