use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Result, SbxnError};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: PathBuf,
    pub original: Option<String>,
    pub updated: String,
}

pub fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(SbxnError::new(format!(
            "cannot read {}: {error}",
            path.display()
        ))),
    }
}

pub fn apply_changes(changes: &[FileChange]) -> Result<()> {
    let pending: Vec<(usize, &FileChange)> = changes
        .iter()
        .enumerate()
        .filter(|(_, change)| change.original.as_deref() != Some(change.updated.as_str()))
        .collect();
    if pending.is_empty() {
        return Ok(());
    }

    let mut staged: Vec<(usize, PathBuf)> = Vec::new();
    for (index, change) in &pending {
        if let Err(error) = stage_change(*index, change, &mut staged) {
            cleanup_temps(&staged);
            return Err(error);
        }
    }

    let mut committed: Vec<(usize, &FileChange)> = Vec::new();
    for (index, temp) in &staged {
        let change = &changes[*index];
        if let Err(error) = fs::rename(temp, &change.path) {
            let mut message = format!("cannot replace {}: {error}", change.path.display());
            for (committed_index, committed_change) in committed.iter().rev() {
                if let Err(rollback_error) = restore_change(committed_change) {
                    message.push_str(&format!(
                        "; rollback of {} failed: {rollback_error}",
                        changes[*committed_index].path.display()
                    ));
                }
            }
            let remaining: Vec<(usize, PathBuf)> = staged
                .into_iter()
                .filter(|(staged_index, _)| {
                    !committed
                        .iter()
                        .any(|(committed_index, _)| committed_index == staged_index)
                })
                .collect();
            cleanup_temps(&remaining);
            return Err(SbxnError::new(message));
        }
        committed.push((*index, change));
    }

    Ok(())
}

fn stage_change(
    index: usize,
    change: &FileChange,
    staged: &mut Vec<(usize, PathBuf)>,
) -> Result<()> {
    let parent = change.path.parent().ok_or_else(|| {
        SbxnError::new(format!(
            "cannot determine parent directory of {}",
            change.path.display()
        ))
    })?;
    fs::create_dir_all(parent)
        .map_err(|error| SbxnError::new(format!("cannot create {}: {error}", parent.display())))?;
    let file_name = change
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config");
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(
        ".{file_name}.sbxn-{}-{counter}.tmp",
        std::process::id()
    ));
    fs::write(&temp, &change.updated).map_err(|error| {
        let _ = fs::remove_file(&temp);
        SbxnError::new(format!(
            "cannot write temporary file {}: {error}",
            temp.display()
        ))
    })?;
    if let Ok(metadata) = fs::metadata(&change.path) {
        let _ = fs::set_permissions(&temp, metadata.permissions());
    }
    staged.push((index, temp));
    Ok(())
}

fn restore_change(change: &FileChange) -> std::result::Result<(), String> {
    match &change.original {
        Some(original) => {
            let parent = change
                .path
                .parent()
                .ok_or_else(|| "path has no parent directory".to_string())?;
            let file_name = change
                .path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("config");
            let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let temp = parent.join(format!(
                ".{file_name}.sbxn-restore-{}-{counter}.tmp",
                std::process::id()
            ));
            fs::write(&temp, original).map_err(|error| error.to_string())?;
            if let Err(error) = fs::rename(&temp, &change.path) {
                let _ = fs::remove_file(&temp);
                return Err(error.to_string());
            }
            Ok(())
        }
        None => match fs::remove_file(&change.path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.to_string()),
        },
    }
}

fn cleanup_temps(staged: &[(usize, PathBuf)]) {
    for (_, temp) in staged {
        let _ = fs::remove_file(temp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sbxn-store-{name}-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn applies_multiple_file_changes_and_skips_noops() {
        let dir = temp_dir("apply");
        let first = dir.join("a.toml");
        let second = dir.join("nested").join("b.toml");
        fs::write(&first, "old-a").unwrap();
        let changes = vec![
            FileChange {
                path: first.clone(),
                original: Some("old-a".to_string()),
                updated: "new-a".to_string(),
            },
            FileChange {
                path: second.clone(),
                original: None,
                updated: "new-b".to_string(),
            },
        ];
        apply_changes(&changes).unwrap();
        assert_eq!(fs::read_to_string(&first).unwrap(), "new-a");
        assert_eq!(fs::read_to_string(&second).unwrap(), "new-b");

        apply_changes(&changes).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restores_committed_files_when_a_later_replace_fails() {
        let dir = temp_dir("rollback");
        let first = dir.join("a.toml");
        let blocked = dir.join("blocked");
        fs::write(&first, "old-a").unwrap();
        fs::create_dir(&blocked).unwrap();
        let changes = vec![
            FileChange {
                path: first.clone(),
                original: Some("old-a".to_string()),
                updated: "new-a".to_string(),
            },
            FileChange {
                path: blocked,
                original: Some("not-a-file".to_string()),
                updated: "new-b".to_string(),
            },
        ];
        let error = apply_changes(&changes).unwrap_err().to_string();
        assert!(error.contains("cannot replace"), "{error}");
        assert_eq!(fs::read_to_string(&first).unwrap(), "old-a");
        let _ = fs::remove_dir_all(&dir);
    }
}
