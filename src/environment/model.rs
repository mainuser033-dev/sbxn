use std::collections::BTreeMap;
use std::fmt;

use crate::error::{Result, SbxnError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerId {
    Base,
    Profile,
    Project,
}

impl LayerId {
    pub fn name(self) -> &'static str {
        match self {
            LayerId::Base => "base",
            LayerId::Profile => "profile",
            LayerId::Project => "project",
        }
    }

    pub fn is_shared(self) -> bool {
        matches!(self, LayerId::Base | LayerId::Profile)
    }
}

impl fmt::Display for LayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageId {
    Base,
    Profile,
    ToolVersions,
    ProjectMise,
}

impl StorageId {
    pub const ALL: [StorageId; 4] = [
        StorageId::Base,
        StorageId::Profile,
        StorageId::ToolVersions,
        StorageId::ProjectMise,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StorageId::Base => "base.toml",
            StorageId::Profile => "profile.toml",
            StorageId::ToolVersions => ".tool-versions",
            StorageId::ProjectMise => "mise.toml",
        }
    }

    pub fn layer(self) -> LayerId {
        match self {
            StorageId::Base => LayerId::Base,
            StorageId::Profile => LayerId::Profile,
            StorageId::ToolVersions | StorageId::ProjectMise => LayerId::Project,
        }
    }

    pub fn is_shared(self) -> bool {
        self.layer().is_shared()
    }

    pub fn is_toml(self) -> bool {
        !matches!(self, StorageId::ToolVersions)
    }
}

impl fmt::Display for StorageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemKind {
    Tool,
    Package,
}

impl ItemKind {
    pub fn name(self) -> &'static str {
        match self {
            ItemKind::Tool => "tool",
            ItemKind::Package => "package",
        }
    }
}

impl fmt::Display for ItemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub kind: ItemKind,
    pub name: String,
    pub value: String,
    pub source: StorageId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSetting {
    pub value: String,
    pub source: StorageId,
}

impl ResolvedSetting {
    pub fn line(&self, name: &str) -> String {
        format!("{name} {} — {}", self.value, self.source.label())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectiveEnvironment {
    pub tools: BTreeMap<String, ResolvedSetting>,
    pub packages: BTreeMap<String, ResolvedSetting>,
}

impl EffectiveEnvironment {
    pub fn settings(&self, kind: ItemKind) -> &BTreeMap<String, ResolvedSetting> {
        match kind {
            ItemKind::Tool => &self.tools,
            ItemKind::Package => &self.packages,
        }
    }

    pub fn settings_mut(&mut self, kind: ItemKind) -> &mut BTreeMap<String, ResolvedSetting> {
        match kind {
            ItemKind::Tool => &mut self.tools,
            ItemKind::Package => &mut self.packages,
        }
    }

    pub fn lines(&self, kind: ItemKind) -> Vec<String> {
        self.settings(kind)
            .iter()
            .map(|(name, setting)| setting.line(name))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionOrigin {
    VersionFile,
    Manifest,
}

impl SuggestionOrigin {
    pub fn label(self) -> &'static str {
        match self {
            SuggestionOrigin::VersionFile => "version file",
            SuggestionOrigin::Manifest => "manifest",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub tool: String,
    pub version: String,
    pub source: String,
    pub reason: String,
    pub origin: SuggestionOrigin,
}

impl Suggestion {
    pub fn line(&self) -> String {
        format!(
            "{} {} — {} ({}, {})",
            self.tool,
            self.version,
            self.source,
            self.origin.label(),
            self.reason
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSpec {
    pub name: String,
    pub version: Option<String>,
}

const PACKAGE_MANAGERS_WITH_VERSION_IN_NAME: &[&str] = &["brew", "brew-cask", "mas", "nix"];

pub fn parse_item_spec(kind: ItemKind, raw: &str) -> Result<ParsedSpec> {
    let spec = raw.trim();
    validate_atom(spec, "item specification")?;
    match kind {
        ItemKind::Tool => parse_tool_spec(spec),
        ItemKind::Package => parse_package_spec(spec),
    }
}

fn parse_tool_spec(spec: &str) -> Result<ParsedSpec> {
    let split = version_separator(spec);
    let (name, version) = match split {
        Some(index) => {
            let name = &spec[..index];
            let version = &spec[index + 1..];
            if version.is_empty() {
                return Err(SbxnError::new(format!(
                    "tool specification '{spec}' has an empty version after @"
                )));
            }
            validate_atom(version, "tool version")?;
            (name, Some(version.to_string()))
        }
        None => (spec, None),
    };
    validate_item_name(ItemKind::Tool, name)?;
    Ok(ParsedSpec {
        name: name.to_string(),
        version,
    })
}

fn parse_package_spec(spec: &str) -> Result<ParsedSpec> {
    let (manager, package) = spec.split_once(':').ok_or_else(|| {
        SbxnError::new(format!(
            "package specification '{spec}' must use manager:package form"
        ))
    })?;
    if manager.is_empty() || package.is_empty() {
        return Err(SbxnError::new(format!(
            "package specification '{spec}' must use manager:package form"
        )));
    }
    if PACKAGE_MANAGERS_WITH_VERSION_IN_NAME.contains(&manager) {
        validate_item_name(ItemKind::Package, spec)?;
        return Ok(ParsedSpec {
            name: spec.to_string(),
            version: None,
        });
    }
    let split = version_separator(spec);
    let (name, version) = match split {
        Some(index) => {
            let name = &spec[..index];
            let version = &spec[index + 1..];
            if version.is_empty() {
                return Err(SbxnError::new(format!(
                    "package specification '{spec}' has an empty version after @"
                )));
            }
            validate_atom(version, "package version")?;
            (name, Some(version.to_string()))
        }
        None => (spec, None),
    };
    validate_item_name(ItemKind::Package, name)?;
    Ok(ParsedSpec {
        name: name.to_string(),
        version,
    })
}

fn version_separator(spec: &str) -> Option<usize> {
    let index = spec.rfind('@')?;
    if index == 0 {
        return None;
    }
    if let Some(colon) = spec.find(':') {
        if index == colon + 1 {
            return None;
        }
    }
    Some(index)
}

pub fn validate_item_name(kind: ItemKind, name: &str) -> Result<()> {
    validate_atom(name, &format!("{} name", kind.name()))?;
    match kind {
        ItemKind::Package => {
            let (manager, package) = name.split_once(':').ok_or_else(|| {
                SbxnError::new(format!(
                    "package name '{name}' must use manager:package form"
                ))
            })?;
            if manager.is_empty() || package.is_empty() {
                return Err(SbxnError::new(format!(
                    "package name '{name}' must use manager:package form"
                )));
            }
        }
        ItemKind::Tool => {
            if name.ends_with(':') {
                return Err(SbxnError::new(format!(
                    "tool name '{name}' must not end with ':'"
                )));
            }
        }
    }
    Ok(())
}

fn validate_atom(value: &str, what: &str) -> Result<()> {
    if value.is_empty() {
        return Err(SbxnError::new(format!("{what} must not be empty")));
    }
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '"' | '\''))
    {
        return Err(SbxnError::new(format!(
            "{what} '{value}' contains unsupported characters"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_specs_follow_mise_syntax() {
        let spec = parse_item_spec(ItemKind::Tool, "node@24").unwrap();
        assert_eq!(spec.name, "node");
        assert_eq!(spec.version.as_deref(), Some("24"));

        let spec = parse_item_spec(ItemKind::Tool, "python").unwrap();
        assert_eq!(spec.name, "python");
        assert_eq!(spec.version, None);

        let spec = parse_item_spec(ItemKind::Tool, "npm:@scope/pkg").unwrap();
        assert_eq!(spec.name, "npm:@scope/pkg");
        assert_eq!(spec.version, None);

        let spec = parse_item_spec(ItemKind::Tool, "npm:@scope/pkg@1.2.3").unwrap();
        assert_eq!(spec.name, "npm:@scope/pkg");
        assert_eq!(spec.version.as_deref(), Some("1.2.3"));
    }

    #[test]
    fn package_specs_keep_names_that_contain_at() {
        let spec = parse_item_spec(ItemKind::Package, "apt:git@2.43").unwrap();
        assert_eq!(spec.name, "apt:git");
        assert_eq!(spec.version.as_deref(), Some("2.43"));

        let spec = parse_item_spec(ItemKind::Package, "brew:postgresql@17").unwrap();
        assert_eq!(spec.name, "brew:postgresql@17");
        assert_eq!(spec.version, None);

        let spec = parse_item_spec(ItemKind::Package, "apt:git").unwrap();
        assert_eq!(spec.name, "apt:git");
        assert_eq!(spec.version, None);

        assert!(parse_item_spec(ItemKind::Package, "git").is_err());
    }

    #[test]
    fn invalid_atoms_are_rejected() {
        assert!(parse_item_spec(ItemKind::Tool, "").is_err());
        assert!(parse_item_spec(ItemKind::Tool, "node@").is_err());
        assert!(parse_item_spec(ItemKind::Tool, "node 24").is_err());
        assert!(parse_item_spec(ItemKind::Tool, "node\n24").is_err());
        assert!(parse_item_spec(ItemKind::Package, "apt:").is_err());
    }

    #[test]
    fn effective_lines_include_source() {
        let mut env = EffectiveEnvironment::default();
        env.tools.insert(
            "node".to_string(),
            ResolvedSetting {
                value: "22.0.0".to_string(),
                source: StorageId::ToolVersions,
            },
        );
        assert_eq!(
            env.lines(ItemKind::Tool),
            vec!["node 22.0.0 — .tool-versions"]
        );
    }
}
