use std::env;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use fs4::FileExt;

use crate::error::{Result, SbxnError};

pub fn home_dir() -> Result<PathBuf> {
    #[cfg(windows)]
    let home = env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from);
    #[cfg(not(windows))]
    let home = env::var_os("HOME").map(PathBuf::from);

    home.ok_or_else(|| SbxnError::new("cannot determine the user home directory"))
}

pub fn state_dir() -> Result<PathBuf> {
    if let Some(value) = env::var_os("SBXN_STATE_DIR") {
        if !value.is_empty() {
            return Ok(PathBuf::from(value));
        }
    }

    #[cfg(target_os = "windows")]
    {
        let base = env::var_os("LOCALAPPDATA")
            .or_else(|| env::var_os("APPDATA"))
            .map(PathBuf::from)
            .ok_or_else(|| SbxnError::new("cannot determine LOCALAPPDATA or APPDATA"))?;
        return Ok(base.join("sbxn"));
    }

    #[cfg(target_os = "macos")]
    {
        return Ok(home_dir()?.join("Library/Application Support/sbxn"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(value) = env::var_os("XDG_STATE_HOME") {
            if !value.is_empty() {
                return Ok(PathBuf::from(value).join("sbxn"));
            }
        }
        Ok(home_dir()?.join(".local/state/sbxn"))
    }
}

pub fn canonical_workspace(start: &Path) -> Result<PathBuf> {
    let canonical = fs::canonicalize(start).map_err(|e| {
        SbxnError::new(format!("cannot resolve workspace {}: {e}", start.display()))
    })?;
    Ok(strip_verbatim_prefix(canonical))
}

pub fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

/// Stable project identifier derived from the canonical workspace path.
pub fn project_id(workspace: &Path) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    let workspace_text = workspace.to_string_lossy();
    let bytes = workspace_text.as_bytes();
    if cfg!(windows) {
        // Windows paths are case-insensitive; normalize for a stable key.
        for byte in bytes {
            hash ^= byte.to_ascii_lowercase() as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    } else {
        for byte in bytes {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    format!("{hash:016x}")
}

pub fn ensure_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)
        .map_err(|e| SbxnError::new(format!("cannot create {}: {e}", path.display())))
}

pub struct FileLock {
    file: File,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

pub fn lock_file(path: &Path) -> Result<FileLock> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|error| SbxnError::new(format!("cannot open lock {}: {error}", path.display())))?;
    FileExt::lock(&file)
        .map_err(|error| SbxnError::new(format!("cannot lock {}: {error}", path.display())))?;
    Ok(FileLock { file })
}
