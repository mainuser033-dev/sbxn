use crate::environment::model::{
    Declaration, EffectiveEnvironment, ItemKind, ResolvedSetting, StorageId,
};

pub fn storage_rank(source: StorageId) -> u8 {
    match source {
        StorageId::Base => 0,
        StorageId::Profile => 1,
        StorageId::ToolVersions => 2,
        StorageId::ProjectMise => 3,
    }
}

pub fn resolve(declarations: &[Declaration]) -> EffectiveEnvironment {
    let mut ordered: Vec<&Declaration> = declarations.iter().collect();
    ordered.sort_by_key(|declaration| storage_rank(declaration.source));

    let mut environment = EffectiveEnvironment::default();
    for declaration in ordered {
        if declaration.kind == ItemKind::Package
            && matches!(declaration.source, StorageId::ToolVersions)
        {
            continue;
        }
        environment.settings_mut(declaration.kind).insert(
            declaration.name.clone(),
            ResolvedSetting {
                value: declaration.value.clone(),
                source: declaration.source,
            },
        );
    }
    environment
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(kind: ItemKind, name: &str, value: &str, source: StorageId) -> Declaration {
        Declaration {
            kind,
            name: name.to_string(),
            value: value.to_string(),
            source,
        }
    }

    #[test]
    fn layer_priority_is_base_profile_tool_versions_project_mise() {
        let declarations = vec![
            decl(ItemKind::Tool, "node", "22", StorageId::ProjectMise),
            decl(ItemKind::Tool, "node", "20", StorageId::ToolVersions),
            decl(ItemKind::Tool, "node", "18", StorageId::Profile),
            decl(ItemKind::Tool, "node", "16", StorageId::Base),
            decl(ItemKind::Package, "apt:git", "latest", StorageId::Base),
            decl(ItemKind::Package, "apt:git", "2.43", StorageId::ProjectMise),
        ];
        let env = resolve(&declarations);
        let node = &env.tools["node"];
        assert_eq!(node.value, "22");
        assert_eq!(node.source, StorageId::ProjectMise);
        let git = &env.packages["apt:git"];
        assert_eq!(git.value, "2.43");
        assert_eq!(git.source, StorageId::ProjectMise);
    }

    #[test]
    fn lower_layers_remain_effective_when_not_overridden() {
        let declarations = vec![
            decl(ItemKind::Tool, "python", "3.12", StorageId::Profile),
            decl(ItemKind::Tool, "node", "20", StorageId::ToolVersions),
            decl(ItemKind::Tool, "rust", "stable", StorageId::Base),
        ];
        let env = resolve(&declarations);
        assert_eq!(env.tools["python"].source, StorageId::Profile);
        assert_eq!(env.tools["node"].source, StorageId::ToolVersions);
        assert_eq!(env.tools["rust"].source, StorageId::Base);
    }

    #[test]
    fn last_declaration_in_same_source_wins() {
        let declarations = vec![
            decl(ItemKind::Tool, "node", "20", StorageId::ToolVersions),
            decl(ItemKind::Tool, "node", "22", StorageId::ToolVersions),
        ];
        let env = resolve(&declarations);
        assert_eq!(env.tools["node"].value, "22");
    }
}
