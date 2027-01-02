use std::path::Path;

use toml_edit::{DocumentMut, Item};

use crate::environment::model::{validate_item_name, Declaration, ItemKind, StorageId};
use crate::error::{Result, SbxnError};

pub fn parse_toml_declarations(
    raw: &str,
    source: StorageId,
    path: &Path,
) -> Result<Vec<Declaration>> {
    let doc: DocumentMut = raw.parse().map_err(|error| {
        SbxnError::new(format!(
            "cannot parse {} ({}): {error}",
            path.display(),
            source.label()
        ))
    })?;
    let mut declarations = Vec::new();

    if let Some(item) = doc.get("tools") {
        let table = item.as_table().ok_or_else(|| {
            SbxnError::new(format!(
                "cannot parse {}: [tools] must be a table",
                path.display()
            ))
        })?;
        for (name, item) in table.iter() {
            declarations.push(Declaration {
                kind: ItemKind::Tool,
                name: name.to_string(),
                value: display_value(item),
                source,
            });
        }
    }

    if let Some(bootstrap) = doc.get("bootstrap") {
        let bootstrap_table = bootstrap.as_table().ok_or_else(|| {
            SbxnError::new(format!(
                "cannot parse {}: [bootstrap] must be a table",
                path.display()
            ))
        })?;
        if let Some(packages) = bootstrap_table.get("packages") {
            let packages_table = packages.as_table().ok_or_else(|| {
                SbxnError::new(format!(
                    "cannot parse {}: [bootstrap.packages] must be a table",
                    path.display()
                ))
            })?;
            for (name, item) in packages_table.iter() {
                declarations.push(Declaration {
                    kind: ItemKind::Package,
                    name: name.to_string(),
                    value: display_value(item),
                    source,
                });
            }
        }
    }

    Ok(declarations)
}

pub fn parse_tool_versions(raw: &str, path: &Path) -> Result<Vec<Declaration>> {
    let mut declarations = Vec::new();
    for (index, original) in raw.lines().enumerate() {
        let line_number = index + 1;
        let line = original.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let tokens: Vec<&str> = line
            .split_whitespace()
            .take_while(|token| !token.starts_with('#'))
            .collect();
        let Some(name) = tokens.first() else {
            continue;
        };
        if tokens.len() < 2 {
            return Err(SbxnError::new(format!(
                "cannot parse {}:{line_number}: expected a tool name and a version",
                path.display()
            )));
        }
        validate_item_name(ItemKind::Tool, name).map_err(|error| {
            SbxnError::new(format!(
                "cannot parse {}:{line_number}: {error}",
                path.display()
            ))
        })?;
        declarations.push(Declaration {
            kind: ItemKind::Tool,
            name: (*name).to_string(),
            value: tokens[1..].join(" "),
            source: StorageId::ToolVersions,
        });
    }
    Ok(declarations)
}

fn display_value(item: &Item) -> String {
    if let Some(value) = item.as_str() {
        return value.to_string();
    }
    item.to_string().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_versions_parses_comments_and_inline_comments() {
        let raw = "# project tools\nnodejs 22.0.0\n\npython 3.12 # pinned\n";
        let declarations =
            parse_tool_versions(raw, Path::new("/workspace/.tool-versions")).unwrap();
        assert_eq!(declarations.len(), 2);
        assert_eq!(declarations[0].name, "nodejs");
        assert_eq!(declarations[0].value, "22.0.0");
        assert_eq!(declarations[0].source, StorageId::ToolVersions);
        assert_eq!(declarations[1].name, "python");
        assert_eq!(declarations[1].value, "3.12");
    }

    #[test]
    fn tool_versions_reports_line_number() {
        let error = parse_tool_versions("node 22\nbroken\n", Path::new("x"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("x:2"), "{error}");
        assert!(
            error.contains("expected a tool name and a version"),
            "{error}"
        );
    }

    #[test]
    fn toml_parser_reads_tools_and_bootstrap_packages() {
        let raw = r#"
# keep this comment
[tools]
node = "22"
python = "3.12"

[bootstrap.packages]
"apt:git" = "latest"
"#;
        let declarations =
            parse_toml_declarations(raw, StorageId::ProjectMise, Path::new("mise.toml")).unwrap();
        assert_eq!(declarations.len(), 3);
        assert_eq!(declarations[0].kind, ItemKind::Tool);
        assert_eq!(declarations[0].name, "node");
        assert_eq!(declarations[0].value, "22");
        assert_eq!(declarations[2].kind, ItemKind::Package);
        assert_eq!(declarations[2].name, "apt:git");
    }

    #[test]
    fn toml_parser_rejects_wrong_table_types() {
        let error = parse_toml_declarations(
            "tools = 1\n",
            StorageId::ProjectMise,
            Path::new("mise.toml"),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("[tools] must be a table"), "{error}");
    }
}
