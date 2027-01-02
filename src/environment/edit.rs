use std::path::Path;

use toml_edit::{value, DocumentMut, Item, Table, Value};

use crate::environment::model::{validate_item_name, ItemKind};
use crate::error::{Result, SbxnError};

pub fn set_toml_item(
    raw: &str,
    kind: ItemKind,
    name: &str,
    new_value: &str,
    path: &Path,
) -> Result<String> {
    validate_item_name(kind, name)?;
    let mut doc = parse_document(raw, path)?;
    let table = match kind {
        ItemKind::Tool => ensure_table(&mut doc, "tools", path)?,
        ItemKind::Package => ensure_packages_table(&mut doc, path)?,
    };
    match table.get_mut(name) {
        Some(existing) if existing.as_value().is_some() => {
            let decor = existing.as_value().expect("checked above").decor().clone();
            let mut replacement = Value::from(new_value);
            *replacement.decor_mut() = decor;
            *existing = Item::Value(replacement);
        }
        _ => {
            table.insert(name, value(new_value));
        }
    }
    Ok(doc.to_string())
}

pub fn remove_toml_item(raw: &str, kind: ItemKind, name: &str, path: &Path) -> Result<String> {
    let mut doc = parse_document(raw, path)?;
    match kind {
        ItemKind::Tool => {
            let mut empty = false;
            if let Some(item) = doc.get_mut("tools") {
                let table = item.as_table_mut().ok_or_else(|| {
                    SbxnError::new(format!(
                        "cannot edit {}: [tools] must be a table",
                        path.display()
                    ))
                })?;
                table.remove(name);
                empty = table.is_empty() && !table_has_comments(table);
            }
            if empty {
                doc.remove("tools");
            }
        }
        ItemKind::Package => {
            let mut remove_packages = false;
            let mut remove_bootstrap = false;
            if let Some(item) = doc.get_mut("bootstrap") {
                let bootstrap = item.as_table_mut().ok_or_else(|| {
                    SbxnError::new(format!(
                        "cannot edit {}: [bootstrap] must be a table",
                        path.display()
                    ))
                })?;
                if let Some(packages) = bootstrap.get_mut("packages") {
                    let table = packages.as_table_mut().ok_or_else(|| {
                        SbxnError::new(format!(
                            "cannot edit {}: [bootstrap.packages] must be a table",
                            path.display()
                        ))
                    })?;
                    table.remove(name);
                    remove_packages = table.is_empty() && !table_has_comments(table);
                }
                if remove_packages {
                    bootstrap.remove("packages");
                }
                remove_bootstrap = bootstrap.is_empty() && !table_has_comments(bootstrap);
            }
            if remove_bootstrap {
                doc.remove("bootstrap");
            }
        }
    }
    Ok(doc.to_string())
}

pub struct ToolVersionsRemoval {
    pub content: String,
    pub removed: usize,
}

pub fn remove_tool_versions_item(raw: &str, name: &str) -> ToolVersionsRemoval {
    let mut content = String::with_capacity(raw.len());
    let mut removed = 0;
    for segment in raw.split_inclusive('\n') {
        let line = segment.trim();
        let is_declaration = !line.is_empty()
            && !line.starts_with('#')
            && line
                .split_whitespace()
                .next()
                .is_some_and(|tool| tool == name);
        if is_declaration {
            removed += 1;
        } else {
            content.push_str(segment);
        }
    }
    ToolVersionsRemoval { content, removed }
}

fn parse_document(raw: &str, path: &Path) -> Result<DocumentMut> {
    raw.parse()
        .map_err(|error| SbxnError::new(format!("cannot parse {}: {error}", path.display())))
}

fn ensure_table<'a>(doc: &'a mut DocumentMut, key: &str, path: &Path) -> Result<&'a mut Table> {
    if doc.get(key).is_none() {
        doc.insert(key, Item::Table(Table::new()));
    }
    doc.get_mut(key)
        .and_then(Item::as_table_mut)
        .ok_or_else(|| {
            SbxnError::new(format!(
                "cannot edit {}: [{key}] must be a table",
                path.display()
            ))
        })
}

fn table_has_comments(table: &Table) -> bool {
    let decor = table.decor();
    [decor.prefix(), decor.suffix()]
        .into_iter()
        .flatten()
        .filter_map(|raw| raw.as_str())
        .any(|text| text.contains('#'))
}

fn ensure_packages_table<'a>(doc: &'a mut DocumentMut, path: &Path) -> Result<&'a mut Table> {
    if doc.get("bootstrap").is_none() {
        let mut bootstrap = Table::new();
        bootstrap.set_implicit(true);
        doc.insert("bootstrap", Item::Table(bootstrap));
    }
    let bootstrap = doc
        .get_mut("bootstrap")
        .and_then(Item::as_table_mut)
        .ok_or_else(|| {
            SbxnError::new(format!(
                "cannot edit {}: [bootstrap] must be a table",
                path.display()
            ))
        })?;
    if bootstrap.get("packages").is_none() {
        bootstrap.insert("packages", Item::Table(Table::new()));
    }
    bootstrap
        .get_mut("packages")
        .and_then(Item::as_table_mut)
        .ok_or_else(|| {
            SbxnError::new(format!(
                "cannot edit {}: [bootstrap.packages] must be a table",
                path.display()
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_and_remove_preserve_comments_and_other_tables() {
        let raw = r#"# base comment
[tools]
# keep node comment
node = "20" # inline

[env]
FOO = "bar"

[bootstrap.packages]
"apt:git" = "latest"
"#;
        let path = Path::new("base.toml");
        let edited = set_toml_item(raw, ItemKind::Tool, "node", "22", path).unwrap();
        assert!(edited.contains("# keep node comment"));
        assert!(edited.contains("node = \"22\" # inline"));
        assert!(edited.contains("[env]\nFOO = \"bar\""));

        let added = set_toml_item(&edited, ItemKind::Tool, "python", "3.12", path).unwrap();
        assert!(added.contains("python = \"3.12\""));
        assert!(added.contains("[env]\nFOO = \"bar\""));

        let removed = remove_toml_item(&added, ItemKind::Tool, "python", path).unwrap();
        assert!(!removed.contains("python"));
        assert!(removed.contains("node = \"22\" # inline"));

        let removed_node = remove_toml_item(&removed, ItemKind::Tool, "node", path).unwrap();
        assert!(!removed_node.contains("node ="));
        assert!(removed_node.contains("[env]\nFOO = \"bar\""));
        assert!(removed_node.contains("# base comment"));
    }

    #[test]
    fn package_insert_creates_missing_bootstrap_table() {
        let raw = "# profile\n[tools]\n";
        let edited = set_toml_item(
            raw,
            ItemKind::Package,
            "apt:jq",
            "latest",
            Path::new("profile.toml"),
        )
        .unwrap();
        assert!(edited.contains("[bootstrap.packages]"));
        assert!(edited.contains("\"apt:jq\" = \"latest\""));
        assert!(edited.contains("# profile"));

        let removed = remove_toml_item(
            &edited,
            ItemKind::Package,
            "apt:jq",
            Path::new("profile.toml"),
        )
        .unwrap();
        assert!(!removed.contains("bootstrap"));
    }

    #[test]
    fn duplicate_package_keys_are_rejected_by_parser() {
        let raw = "[bootstrap.packages]\n\"apt:git\" = \"1\"\n\"apt:git\" = \"2\"\n";
        assert!(set_toml_item(
            raw,
            ItemKind::Package,
            "apt:jq",
            "latest",
            Path::new("profile.toml")
        )
        .is_err());
    }

    #[test]
    fn tool_versions_removal_preserves_comments_and_line_endings() {
        let raw = "# keep\r\nnode 22\r\npython 3.12 # pin\r\nnode 20\r\n";
        let removed = remove_tool_versions_item(raw, "node");
        assert_eq!(removed.removed, 2);
        assert_eq!(removed.content, "# keep\r\npython 3.12 # pin\r\n");
        let none = remove_tool_versions_item(&removed.content, "node");
        assert_eq!(none.removed, 0);
        assert_eq!(none.content, removed.content);
    }
}
