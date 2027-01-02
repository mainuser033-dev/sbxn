use std::collections::BTreeSet;
use std::path::Path;

use crate::environment::model::{EffectiveEnvironment, Suggestion, SuggestionOrigin};
use crate::environment::store;
use crate::error::Result;

#[derive(Debug, Clone, Default)]
pub struct SuggestionScan {
    pub suggestions: Vec<Suggestion>,
    pub warnings: Vec<String>,
}

pub fn pending_suggestions(workspace: &Path, effective: &EffectiveEnvironment) -> SuggestionScan {
    let mut scan = SuggestionScan::default();
    let mut seen_tools = BTreeSet::new();

    for candidate in version_file_candidates(workspace, &mut scan.warnings) {
        if seen_tools.insert(candidate.tool.clone()) {
            if let Some(suggestion) = build_suggestion(workspace, candidate, &mut scan.warnings) {
                scan.suggestions.push(suggestion);
            }
        }
    }

    for candidate in manifest_candidates(workspace, &mut scan.warnings) {
        if seen_tools.insert(candidate.tool.clone()) {
            if let Some(suggestion) = build_suggestion(workspace, candidate, &mut scan.warnings) {
                scan.suggestions.push(suggestion);
            }
        }
    }

    scan.suggestions
        .retain(|suggestion| !effective.tools.contains_key(&suggestion.tool));
    scan
}

struct Candidate {
    tool: String,
    version: String,
    source: &'static str,
    reason: String,
    origin: SuggestionOrigin,
}

fn version_file_candidates(workspace: &Path, warnings: &mut Vec<String>) -> Vec<Candidate> {
    let mut candidates = Vec::new();

    match read_version_line(workspace, ".python-version") {
        Ok(Some(version)) => candidates.push(Candidate {
            tool: "python".to_string(),
            version: normalize_version(&version).to_string(),
            source: ".python-version",
            reason: "pins Python".to_string(),
            origin: SuggestionOrigin::VersionFile,
        }),
        Ok(None) => {}
        Err(error) => warnings.push(format!("cannot detect python: {error}")),
    }

    for file in [".nvmrc", ".node-version"] {
        match read_version_line(workspace, file) {
            Ok(Some(version)) => {
                candidates.push(Candidate {
                    tool: "node".to_string(),
                    version: normalize_version(&version).to_string(),
                    source: file,
                    reason: "pins Node.js".to_string(),
                    origin: SuggestionOrigin::VersionFile,
                });
                break;
            }
            Ok(None) => {}
            Err(error) => warnings.push(format!("cannot detect node: {error}")),
        }
    }

    match rust_toolchain_candidate(workspace) {
        Ok(Some(channel)) => candidates.push(Candidate {
            tool: "rust".to_string(),
            version: channel,
            source: "rust-toolchain.toml",
            reason: "pins Rust toolchain".to_string(),
            origin: SuggestionOrigin::VersionFile,
        }),
        Ok(None) => {}
        Err(error) => warnings.push(format!("cannot detect rust: {error}")),
    }

    candidates
}

fn rust_toolchain_candidate(workspace: &Path) -> Result<Option<String>> {
    let path = workspace.join("rust-toolchain.toml");
    let Some(raw) = store::read_optional(&path)? else {
        return Ok(None);
    };
    let parsed: toml::Value = toml::from_str(&raw).map_err(|error| {
        crate::error::SbxnError::new(format!("cannot parse {}: {error}", path.display()))
    })?;
    let channel = parsed
        .get("toolchain")
        .and_then(|value| value.get("channel"))
        .and_then(|value| value.as_str())
        .ok_or_else(|| {
            crate::error::SbxnError::new(format!(
                "{} does not define [toolchain].channel",
                path.display()
            ))
        })?;
    let channel = normalize_version(channel.trim());
    if channel.is_empty() {
        return Ok(None);
    }
    Ok(Some(channel.to_string()))
}

fn read_version_line(workspace: &Path, file: &'static str) -> Result<Option<String>> {
    let path = workspace.join(file);
    let Some(raw) = store::read_optional(&path)? else {
        return Ok(None);
    };
    let value = raw
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split_whitespace().next().unwrap_or("").to_string());
    match value {
        Some(value) if !value.is_empty() => Ok(Some(value)),
        Some(_) => Err(crate::error::SbxnError::new(format!(
            "cannot parse {}: empty version",
            path.display()
        ))),
        None => Ok(None),
    }
}

fn normalize_version(version: &str) -> &str {
    let bytes = version.as_bytes();
    if bytes.len() > 1 && (bytes[0] == b'v' || bytes[0] == b'V') && bytes[1].is_ascii_digit() {
        &version[1..]
    } else {
        version
    }
}

fn manifest_candidates(workspace: &Path, warnings: &mut Vec<String>) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let mut seen = BTreeSet::new();

    for (file, tool, reason) in [
        ("package.json", "node", "declares a Node.js project"),
        ("pyproject.toml", "python", "declares a Python project"),
        ("requirements.txt", "python", "declares Python dependencies"),
        ("Cargo.toml", "rust", "declares a Rust package"),
    ] {
        match store::read_optional(&workspace.join(file)) {
            Ok(Some(_)) if seen.insert(tool) => candidates.push(Candidate {
                tool: tool.to_string(),
                version: "latest".to_string(),
                source: file,
                reason: reason.to_string(),
                origin: SuggestionOrigin::Manifest,
            }),
            Ok(_) => {}
            Err(error) => warnings.push(format!("cannot detect {tool}: {error}")),
        }
    }

    match store::read_optional(&workspace.join("go.mod")) {
        Ok(Some(raw)) => {
            let version = go_version(&raw).unwrap_or_else(|| "latest".to_string());
            candidates.push(Candidate {
                tool: "go".to_string(),
                version,
                source: "go.mod",
                reason: "declares a Go module".to_string(),
                origin: SuggestionOrigin::Manifest,
            });
        }
        Ok(None) => {}
        Err(error) => warnings.push(format!("cannot detect go: {error}")),
    }

    candidates
}

fn go_version(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let line = line.split("//").next().unwrap_or("").trim();
        let mut parts = line.split_whitespace();
        if parts.next() == Some("go") {
            if let Some(version) = parts.next() {
                if !version.is_empty() {
                    return Some(version.to_string());
                }
            }
        }
    }
    None
}

fn build_suggestion(
    workspace: &Path,
    candidate: Candidate,
    warnings: &mut Vec<String>,
) -> Option<Suggestion> {
    match store::read_optional(&workspace.join(candidate.source)) {
        Ok(_) => Some(Suggestion {
            tool: candidate.tool,
            version: candidate.version,
            source: candidate.source.to_string(),
            reason: candidate.reason,
            origin: candidate.origin,
        }),
        Err(error) => {
            warnings.push(format!("cannot detect {}: {error}", candidate.tool));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::model::StorageId;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sbxn-detect-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn version_files_are_detected_with_priority_over_manifests() {
        let dir = temp_dir("priority");
        fs::write(dir.join(".nvmrc"), "v22\n").unwrap();
        fs::write(dir.join("package.json"), "{}\n").unwrap();
        fs::write(dir.join(".python-version"), "3.12.4\n").unwrap();
        fs::write(dir.join("pyproject.toml"), "[project]\n").unwrap();
        let scan = pending_suggestions(&dir, &EffectiveEnvironment::default());
        assert!(scan.warnings.is_empty(), "{:?}", scan.warnings);
        let pending = scan.suggestions;
        let node = pending.iter().find(|s| s.tool == "node").unwrap();
        assert_eq!(node.version, "22");
        assert_eq!(node.source, ".nvmrc");
        assert_eq!(node.origin, SuggestionOrigin::VersionFile);
        assert_eq!(pending.iter().filter(|s| s.tool == "node").count(), 1);
        let python = pending.iter().find(|s| s.tool == "python").unwrap();
        assert_eq!(python.source, ".python-version");
        assert_eq!(pending.iter().filter(|s| s.tool == "python").count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifests_are_detected_and_skip_declared_tools() {
        let dir = temp_dir("manifests");
        fs::write(dir.join("package.json"), "{}\n").unwrap();
        fs::write(dir.join("go.mod"), "module example.com/x\n\ngo 1.22\n").unwrap();
        let mut effective = EffectiveEnvironment::default();
        effective.tools.insert(
            "node".to_string(),
            crate::environment::model::ResolvedSetting {
                value: "24".to_string(),
                source: StorageId::ProjectMise,
            },
        );

        let scan = pending_suggestions(&dir, &effective);
        assert!(scan.warnings.is_empty(), "{:?}", scan.warnings);
        assert!(scan.suggestions.iter().all(|s| s.tool != "node"));
        let go = scan.suggestions.iter().find(|s| s.tool == "go").unwrap();
        assert_eq!(go.version, "1.22");
        assert_eq!(go.origin, SuggestionOrigin::Manifest);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_source_is_reported_as_warning_and_other_sources_continue() {
        let dir = temp_dir("broken");
        fs::write(dir.join("rust-toolchain.toml"), "not = [toml\n").unwrap();
        fs::write(dir.join(".python-version"), "3.12.4\n").unwrap();
        let scan = pending_suggestions(&dir, &EffectiveEnvironment::default());
        assert!(scan
            .warnings
            .iter()
            .any(|w| w.contains("cannot detect rust")));
        assert!(scan.suggestions.iter().any(|s| s.tool == "python"));
        assert!(!scan.suggestions.iter().any(|s| s.tool == "rust"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rust_toolchain_and_go_versions_are_parsed() {
        let dir = temp_dir("parsers");
        fs::write(
            dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.88.0\"\n",
        )
        .unwrap();
        fs::write(dir.join("go.mod"), "module x\n\ngo 1.23.1 // toolchain\n").unwrap();
        let scan = pending_suggestions(&dir, &EffectiveEnvironment::default());
        assert!(scan.warnings.is_empty(), "{:?}", scan.warnings);
        assert!(scan
            .suggestions
            .iter()
            .any(|s| s.tool == "rust" && s.version == "1.88.0"));
        assert!(scan
            .suggestions
            .iter()
            .any(|s| s.tool == "go" && s.version == "1.23.1"));
        let _ = fs::remove_dir_all(&dir);
    }
}
