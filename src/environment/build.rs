use std::fs::{self, File, OpenOptions};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use fs4::FileExt;

use crate::environment::sha256_hex;
use crate::error::{Result, SbxnError};
use crate::paths;

static CONTEXT_COUNTER: AtomicU64 = AtomicU64::new(0);
const STALE_CONTEXT_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    pub path: PathBuf,
    pub content: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildSpec {
    pub kind: &'static str,
    pub tag: String,
    pub fingerprint: String,
    pub dockerfile: String,
    pub files: Vec<ContextFile>,
}

impl BuildSpec {
    pub fn new(
        kind: &'static str,
        tag: impl Into<String>,
        fingerprint: impl Into<String>,
        dockerfile: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            tag: tag.into(),
            fingerprint: fingerprint.into(),
            dockerfile: dockerfile.into(),
            files: Vec::new(),
        }
    }

    pub fn with_file(mut self, path: impl Into<PathBuf>, content: impl AsRef<[u8]>) -> Self {
        self.files.push(ContextFile {
            path: path.into(),
            content: content.as_ref().to_vec(),
        });
        self
    }
}

const CONTEXT_LOCK_FILE: &str = ".sbxn-lock";

pub struct BuildContext {
    dir: PathBuf,
    dockerfile: PathBuf,
    lock: Option<File>,
}

impl BuildContext {
    pub fn materialize(spec: &BuildSpec) -> Result<Self> {
        let root = contexts_root();
        paths::ensure_dir(&root)?;
        let dir = loop {
            let counter = CONTEXT_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = root.join(format!(
                "sbxn-ctx-{}-{counter}-{}",
                std::process::id(),
                spec.kind
            ));
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(SbxnError::new(format!(
                        "cannot create build context {}: {error}",
                        candidate.display()
                    )));
                }
            }
        };
        let lock_path = dir.join(CONTEXT_LOCK_FILE);
        let lock = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .map_err(|error| {
                let _ = fs::remove_dir_all(&dir);
                SbxnError::new(format!(
                    "cannot create build context lock {}: {error}",
                    lock_path.display()
                ))
            })?;
        FileExt::lock(&lock).map_err(|error| {
            let _ = fs::remove_dir_all(&dir);
            SbxnError::new(format!(
                "cannot lock build context {}: {error}",
                dir.display()
            ))
        })?;
        let context = Self {
            dockerfile: dir.join("Dockerfile"),
            dir,
            lock: Some(lock),
        };
        if let Err(error) = context.populate(spec) {
            drop(context);
            return Err(error);
        }
        Ok(context)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn dockerfile(&self) -> &Path {
        &self.dockerfile
    }

    fn populate(&self, spec: &BuildSpec) -> Result<()> {
        fs::write(&self.dockerfile, &spec.dockerfile).map_err(|error| {
            SbxnError::new(format!(
                "cannot write {}: {error}",
                self.dockerfile.display()
            ))
        })?;
        for file in &spec.files {
            validate_relative(&file.path)?;
            let target = self.dir.join(&file.path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    SbxnError::new(format!("cannot create {}: {error}", parent.display()))
                })?;
            }
            fs::write(&target, &file.content).map_err(|error| {
                SbxnError::new(format!("cannot write {}: {error}", target.display()))
            })?;
        }
        Ok(())
    }
}

impl Drop for BuildContext {
    fn drop(&mut self) {
        self.lock.take();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub fn contexts_root() -> PathBuf {
    std::env::temp_dir().join("sbxn").join("contexts")
}

pub fn cleanup_stale_contexts() -> Result<()> {
    cleanup_stale_contexts_in(&contexts_root(), STALE_CONTEXT_AGE)
}

fn cleanup_stale_contexts_in(root: &Path, max_age: Duration) -> Result<()> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(SbxnError::new(format!(
                "cannot read build context root {}: {error}",
                root.display()
            )));
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("sbxn-ctx-") {
            continue;
        }
        let path = entry.path();
        let metadata = match entry.metadata() {
            Ok(metadata) if metadata.is_dir() => metadata,
            _ => continue,
        };
        if context_is_abandoned(&path) {
            let _ = fs::remove_dir_all(&path);
            continue;
        }
        let age = metadata
            .modified()
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .unwrap_or_default();
        if path.join(CONTEXT_LOCK_FILE).exists() {
            continue;
        }
        if age >= max_age {
            let _ = fs::remove_dir_all(&path);
        }
    }
    Ok(())
}

fn context_is_abandoned(dir: &Path) -> bool {
    let lock_path = dir.join(CONTEXT_LOCK_FILE);
    let file = match OpenOptions::new().read(true).write(true).open(&lock_path) {
        Ok(file) => file,
        Err(_) => return false,
    };
    match FileExt::try_lock(&file) {
        Ok(()) => {
            let _ = FileExt::unlock(&file);
            true
        }
        Err(_) => false,
    }
}

fn validate_relative(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err(SbxnError::new("build context path must not be empty"));
    }
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(SbxnError::new(format!(
                "build context path must be relative: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

pub struct TagLock {
    file: File,
}

impl Drop for TagLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

pub fn lock_tag(state_dir: &Path, tag: &str) -> Result<TagLock> {
    let path = tag_lock_path(state_dir, tag);
    if let Some(parent) = path.parent() {
        paths::ensure_dir(parent)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| {
            SbxnError::new(format!(
                "cannot open build lock {}: {error}",
                path.display()
            ))
        })?;
    FileExt::lock(&file)
        .map_err(|error| SbxnError::new(format!("cannot lock build tag {tag}: {error}")))?;
    Ok(TagLock { file })
}

fn tag_lock_path(state_dir: &Path, tag: &str) -> PathBuf {
    let digest = sha256_hex(&[tag.as_bytes()]);
    state_dir
        .join("run")
        .join("locks")
        .join(format!("{digest}.lock"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn temp_state(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sbxn-build-{name}-{}-{}",
            std::process::id(),
            CONTEXT_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_spec() -> BuildSpec {
        BuildSpec::new(
            "project",
            "sbxn-test:local",
            "fingerprint",
            "FROM scratch\n",
        )
        .with_file("profile.toml", "[tools]\n")
        .with_file("project/mise.toml", "[tools]\nnode = \"24\"\n")
    }

    #[test]
    fn context_is_materialized_and_removed_on_drop() {
        let spec = sample_spec();
        let context = BuildContext::materialize(&spec).unwrap();
        let dir = context.dir().to_path_buf();
        assert!(dir.is_dir());
        assert!(context.dockerfile().is_file());
        assert_eq!(
            fs::read_to_string(context.dir().join("project/mise.toml")).unwrap(),
            "[tools]\nnode = \"24\"\n"
        );
        drop(context);
        assert!(!dir.exists());
    }

    #[test]
    fn failed_materialization_cleans_up_context() {
        let spec =
            BuildSpec::new("base", "tag", "fp", "FROM scratch\n").with_file("../escape", "bad");
        assert!(BuildContext::materialize(&spec).is_err());
        let root = contexts_root();
        assert!(!fs::read_dir(&root)
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains("base")));
    }

    #[test]
    fn concurrent_contexts_are_unique_and_do_not_delete_each_other() {
        let spec = sample_spec();
        let barrier = Arc::new(Barrier::new(2));
        let mut handles = Vec::new();
        for index in 0..2 {
            let spec = spec.clone();
            let barrier = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                let context = BuildContext::materialize(&spec).unwrap();
                fs::create_dir_all(context.dir().join("marker")).unwrap();
                fs::write(
                    context.dir().join("marker").join("owner"),
                    index.to_string(),
                )
                .unwrap();
                barrier.wait();
                let dir = context.dir().to_path_buf();
                assert!(dir.join("marker").join("owner").is_file());
                drop(context);
                assert!(!dir.exists());
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
    }

    #[test]
    fn stale_contexts_are_removed_but_fresh_ones_are_kept() {
        let root = temp_state("cleanup-root");
        let stale = root.join("sbxn-ctx-1-0-project");
        let fresh = root.join("sbxn-ctx-2-0-project");
        let other = root.join("other-dir");
        fs::create_dir_all(&stale).unwrap();
        fs::create_dir_all(&fresh).unwrap();
        fs::create_dir_all(&other).unwrap();
        cleanup_stale_contexts_in(&root, Duration::from_secs(60 * 60)).unwrap();
        assert!(stale.is_dir());
        assert!(fresh.is_dir());
        cleanup_stale_contexts_in(&root, Duration::ZERO).unwrap();
        assert!(!stale.exists());
        assert!(!fresh.exists());
        assert!(other.is_dir());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn abandoned_context_is_removed_immediately_but_active_context_is_kept() {
        let root = temp_state("abandoned-root");
        let active = BuildContext::materialize(&sample_spec()).unwrap();
        let active_dir = active.dir().to_path_buf();

        let abandoned = root.join("sbxn-ctx-99-0-project");
        fs::create_dir_all(&abandoned).unwrap();
        let lock_path = abandoned.join(CONTEXT_LOCK_FILE);
        fs::write(&lock_path, "").unwrap();

        cleanup_stale_contexts_in(&root, Duration::from_secs(24 * 60 * 60)).unwrap();
        assert!(!abandoned.exists());
        assert!(active_dir.is_dir());
        drop(active);
        assert!(!active_dir.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn abandoned_context_without_lock_is_cleaned_after_age_threshold() {
        let root = temp_state("legacy-root");
        let abandoned = root.join("sbxn-ctx-99-0-project");
        fs::create_dir_all(&abandoned).unwrap();
        cleanup_stale_contexts_in(&root, Duration::from_secs(60 * 60)).unwrap();
        assert!(abandoned.is_dir());
        cleanup_stale_contexts_in(&root, Duration::ZERO).unwrap();
        assert!(!abandoned.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn tag_lock_conflicts_across_handles_and_releases_on_drop() {
        let state = temp_state("lock");
        let path = tag_lock_path(&state, "sbxn-base:local");
        assert!(path.starts_with(state.join("run").join("locks")));
        let first = lock_tag(&state, "sbxn-base:local").unwrap();
        let second = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .unwrap();
        assert!(FileExt::try_lock(&second).is_err());
        drop(first);
        FileExt::try_lock(&second).unwrap();
        FileExt::unlock(&second).unwrap();
        let _ = fs::remove_dir_all(&state);
    }
}
