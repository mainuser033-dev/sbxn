use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use crate::environment::edit;
use crate::environment::model::{
    parse_item_spec, Declaration, EffectiveEnvironment, ItemKind, LayerId, StorageId,
};
use crate::environment::parse::{parse_toml_declarations, parse_tool_versions};
use crate::environment::resolve;
use crate::environment::store::{self, FileChange};
use crate::environment::{LayerFiles, DEFAULT_BASE_TOML, DEFAULT_PROFILE_TOML};
use crate::error::{Result, SbxnError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Add {
        layer: LayerId,
        kind: ItemKind,
        spec: String,
    },
    Remove {
        source: Option<StorageId>,
        kind: ItemKind,
        spec: String,
    },
    Move {
        from: Option<StorageId>,
        to: LayerId,
        kind: ItemKind,
        spec: String,
    },
}

#[derive(Debug, Clone)]
pub struct ChangePlan {
    pub action: String,
    pub changes: Vec<FileChange>,
    pub warnings: Vec<String>,
    pub requires_confirmation: bool,
    pub effective_after: EffectiveEnvironment,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub applied: bool,
    pub plan: ChangePlan,
}

pub trait Confirm {
    fn confirm(&mut self, plan: &ChangePlan) -> Result<bool>;
}

pub struct AlwaysConfirm;

impl Confirm for AlwaysConfirm {
    fn confirm(&mut self, plan: &ChangePlan) -> Result<bool> {
        for warning in &plan.warnings {
            println!("warning: {warning}");
        }
        Ok(true)
    }
}

#[cfg(test)]
pub struct NeverConfirm;

#[cfg(test)]
impl Confirm for NeverConfirm {
    fn confirm(&mut self, _plan: &ChangePlan) -> Result<bool> {
        Ok(false)
    }
}

pub struct StdioConfirm;

impl Confirm for StdioConfirm {
    fn confirm(&mut self, plan: &ChangePlan) -> Result<bool> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            let warnings = if plan.warnings.is_empty() {
                String::new()
            } else {
                format!(": {}", plan.warnings.join("; "))
            };
            return Err(SbxnError::new(format!(
                "confirmation required{warnings}; re-run with --noconfirm to apply non-interactively"
            )));
        }
        for warning in &plan.warnings {
            println!("warning: {warning}");
        }
        print!("Proceed? [y/N] ");
        io::stdout()
            .flush()
            .map_err(|error| SbxnError::new(format!("cannot write prompt: {error}")))?;
        let mut answer = String::new();
        io::stdin()
            .read_line(&mut answer)
            .map_err(|error| SbxnError::new(format!("cannot read confirmation: {error}")))?;
        let answer = answer.trim().to_ascii_lowercase();
        Ok(answer == "y" || answer == "yes")
    }
}

pub fn execute(
    operation: Operation,
    layers: &LayerFiles,
    confirm: &mut dyn Confirm,
) -> Result<Outcome> {
    let plan = plan(operation, layers)?;
    execute_plan(plan, confirm)
}

pub fn execute_plan(plan: ChangePlan, confirm: &mut dyn Confirm) -> Result<Outcome> {
    if plan.requires_confirmation && !plan.changes.is_empty() && !confirm.confirm(&plan)? {
        return Ok(Outcome {
            applied: false,
            plan,
        });
    }
    store::apply_changes(&plan.changes)?;
    Ok(Outcome {
        applied: true,
        plan,
    })
}

pub fn plan(operation: Operation, layers: &LayerFiles) -> Result<ChangePlan> {
    let snapshot = Snapshot::load(layers)?;
    match operation {
        Operation::Add { layer, kind, spec } => plan_add(&snapshot, layers, layer, kind, &spec),
        Operation::Remove { source, kind, spec } => {
            plan_remove(&snapshot, layers, source, kind, &spec)
        }
        Operation::Move {
            from,
            to,
            kind,
            spec,
        } => plan_move(&snapshot, layers, from, to, kind, &spec),
    }
}

pub fn all_declarations(layers: &LayerFiles) -> Result<Vec<Declaration>> {
    Ok(Snapshot::load(layers)?.declarations)
}

pub fn current_effective(layers: &LayerFiles) -> Result<EffectiveEnvironment> {
    let snapshot = Snapshot::load(layers)?;
    Ok(resolve::resolve(&snapshot.declarations))
}

struct Snapshot {
    contents: BTreeMap<StorageId, Option<String>>,
    declarations: Vec<Declaration>,
}

impl Snapshot {
    fn load(layers: &LayerFiles) -> Result<Self> {
        let mut contents = BTreeMap::new();
        let mut declarations = Vec::new();
        for source in StorageId::ALL {
            let path = path_for(layers, source);
            let content = store::read_optional(&path)?;
            if let Some(raw) = content.as_deref().or_else(|| default_content(source)) {
                declarations.extend(parse_source(source, raw, &path)?);
            }
            contents.insert(source, content);
        }
        Ok(Self {
            contents,
            declarations,
        })
    }

    fn effective_with(
        &self,
        layers: &LayerFiles,
        changes: &[FileChange],
    ) -> Result<EffectiveEnvironment> {
        let mut contents = self.contents.clone();
        for change in changes {
            let source = source_for_path(layers, &change.path).ok_or_else(|| {
                SbxnError::new(format!(
                    "internal error: change path {} is not a known layer file",
                    change.path.display()
                ))
            })?;
            contents.insert(source, Some(change.updated.clone()));
        }
        let mut declarations = Vec::new();
        for source in StorageId::ALL {
            let raw = contents
                .get(&source)
                .and_then(|content| content.as_deref())
                .or_else(|| default_content(source));
            if let Some(raw) = raw {
                declarations.extend(parse_source(source, raw, &path_for(layers, source))?);
            }
        }
        Ok(resolve::resolve(&declarations))
    }
}

fn default_content(source: StorageId) -> Option<&'static str> {
    match source {
        StorageId::Base => Some(DEFAULT_BASE_TOML),
        StorageId::Profile => Some(DEFAULT_PROFILE_TOML),
        StorageId::ToolVersions | StorageId::ProjectMise => None,
    }
}

fn parse_source(source: StorageId, raw: &str, path: &Path) -> Result<Vec<Declaration>> {
    match source {
        StorageId::ToolVersions => parse_tool_versions(raw, path),
        _ => parse_toml_declarations(raw, source, path),
    }
}

fn path_for(layers: &LayerFiles, source: StorageId) -> PathBuf {
    match source {
        StorageId::Base => layers.base.clone(),
        StorageId::Profile => layers.profile.clone(),
        StorageId::ToolVersions => layers.project_tool_versions.clone(),
        StorageId::ProjectMise => layers.project_mise.clone(),
    }
}

fn source_for_path(layers: &LayerFiles, path: &Path) -> Option<StorageId> {
    StorageId::ALL
        .into_iter()
        .find(|source| path_for(layers, *source) == path)
}

fn target_storage(layer: LayerId) -> StorageId {
    match layer {
        LayerId::Base => StorageId::Base,
        LayerId::Profile => StorageId::Profile,
        LayerId::Project => StorageId::ProjectMise,
    }
}

fn editable_base(snapshot: &Snapshot, target: StorageId) -> String {
    snapshot
        .contents
        .get(&target)
        .and_then(Clone::clone)
        .unwrap_or_else(|| match target {
            StorageId::Base => DEFAULT_BASE_TOML.to_string(),
            StorageId::Profile => DEFAULT_PROFILE_TOML.to_string(),
            StorageId::ProjectMise => String::new(),
            StorageId::ToolVersions => String::new(),
        })
}

fn prepare_add(
    snapshot: &Snapshot,
    layers: &LayerFiles,
    target: StorageId,
    kind: ItemKind,
    name: &str,
    value: &str,
) -> Result<FileChange> {
    if !target.is_toml() {
        return Err(SbxnError::new(
            "adding to .tool-versions is not supported; add to mise.toml instead",
        ));
    }
    let base = editable_base(snapshot, target);
    let path = path_for(layers, target);
    let updated = edit::set_toml_item(&base, kind, name, value, &path)?;
    Ok(FileChange {
        path,
        original: snapshot.contents.get(&target).cloned().flatten(),
        updated,
    })
}

fn plan_add(
    snapshot: &Snapshot,
    layers: &LayerFiles,
    layer: LayerId,
    kind: ItemKind,
    spec: &str,
) -> Result<ChangePlan> {
    let parsed = parse_item_spec(kind, spec)?;
    let value = parsed.version.unwrap_or_else(|| "latest".to_string());
    let target = target_storage(layer);
    let change = prepare_add(snapshot, layers, target, kind, &parsed.name, &value)?;
    let changes = vec![change];
    let effective_after = snapshot.effective_with(layers, &changes)?;
    Ok(ChangePlan {
        action: format!(
            "add {} {} = {} to {} ({})",
            kind,
            parsed.name,
            value,
            layer,
            target.label()
        ),
        changes,
        warnings: Vec::new(),
        requires_confirmation: false,
        effective_after,
    })
}

fn locate_declaration<'a>(
    snapshot: &'a Snapshot,
    source: Option<StorageId>,
    kind: ItemKind,
    name: &str,
) -> Result<&'a Declaration> {
    let matches: Vec<&Declaration> = snapshot
        .declarations
        .iter()
        .filter(|declaration| {
            declaration.kind == kind
                && declaration.name == name
                && source.is_none_or(|wanted| declaration.source == wanted)
        })
        .collect();
    match matches.last() {
        Some(declaration) => Ok(declaration),
        None => {
            let where_text = source
                .map(|source| format!(" in {}", source.label()))
                .unwrap_or_default();
            Err(SbxnError::new(format!(
                "{} '{}' is not declared{}",
                kind.name(),
                name,
                where_text
            )))
        }
    }
}

fn check_version(declaration: &Declaration, requested: Option<&str>) -> Result<()> {
    if let Some(requested) = requested {
        if declaration.value != requested {
            return Err(SbxnError::new(format!(
                "{} '{}' is declared as '{}', not '{}'",
                declaration.kind.name(),
                declaration.name,
                declaration.value,
                requested
            )));
        }
    }
    Ok(())
}

fn prepare_remove(
    snapshot: &Snapshot,
    layers: &LayerFiles,
    declaration: &Declaration,
) -> Result<FileChange> {
    let source = declaration.source;
    let path = path_for(layers, source);
    let original = snapshot.contents.get(&source).cloned().flatten();
    let updated = if source == StorageId::ToolVersions {
        let raw = original.as_deref().ok_or_else(|| {
            SbxnError::new(format!(
                "cannot read {} for {} '{}'",
                source.label(),
                declaration.kind.name(),
                declaration.name
            ))
        })?;
        let removal = edit::remove_tool_versions_item(raw, &declaration.name);
        if removal.removed == 0 {
            return Err(SbxnError::new(format!(
                "tool '{}' is not present in {}",
                declaration.name,
                path.display()
            )));
        }
        removal.content
    } else {
        let raw = editable_base(snapshot, source);
        edit::remove_toml_item(&raw, declaration.kind, &declaration.name, &path)?
    };
    Ok(FileChange {
        path,
        original,
        updated,
    })
}

fn plan_remove(
    snapshot: &Snapshot,
    layers: &LayerFiles,
    source: Option<StorageId>,
    kind: ItemKind,
    spec: &str,
) -> Result<ChangePlan> {
    let parsed = parse_item_spec(kind, spec)?;
    let declaration = locate_declaration(snapshot, source, kind, &parsed.name)?;
    check_version(declaration, parsed.version.as_deref())?;
    let change = prepare_remove(snapshot, layers, declaration)?;
    let changes = vec![change];

    let mut warnings = Vec::new();
    if declaration.source.is_shared() {
        warnings.push(format!(
            "removing {} '{}' from {} affects every project using the {} layer",
            kind.name(),
            declaration.name,
            declaration.source.label(),
            declaration.source.layer()
        ));
    }
    if kind == ItemKind::Package {
        warnings.push(format!(
            "bootstrap packages are used while building and running the sandbox; removing '{}' may degrade the environment",
            declaration.name
        ));
    }
    let effective_after = snapshot.effective_with(layers, &changes)?;
    Ok(ChangePlan {
        action: format!(
            "remove {} '{}' from {} ({})",
            kind.name(),
            declaration.name,
            declaration.source.layer(),
            declaration.source.label()
        ),
        changes,
        warnings,
        requires_confirmation: true,
        effective_after,
    })
}

fn plan_move(
    snapshot: &Snapshot,
    layers: &LayerFiles,
    from: Option<StorageId>,
    to: LayerId,
    kind: ItemKind,
    spec: &str,
) -> Result<ChangePlan> {
    let parsed = parse_item_spec(kind, spec)?;
    let declaration = locate_declaration(snapshot, from, kind, &parsed.name)?;
    check_version(declaration, parsed.version.as_deref())?;
    let target = target_storage(to);
    if declaration.source == target {
        return Err(SbxnError::new(format!(
            "{} '{}' is already declared in {}",
            kind.name(),
            declaration.name,
            target.label()
        )));
    }

    if let Some(existing) = snapshot.declarations.iter().find(|candidate| {
        candidate.kind == kind && candidate.name == declaration.name && candidate.source == target
    }) {
        if existing.value != declaration.value {
            return Err(SbxnError::new(format!(
                "{} '{}' is already declared as '{}' in {}; remove it or use add to replace it",
                kind.name(),
                declaration.name,
                existing.value,
                target.label()
            )));
        }
    }

    let target_change = prepare_add(
        snapshot,
        layers,
        target,
        kind,
        &declaration.name,
        &declaration.value,
    )?;
    let source_change = prepare_remove(snapshot, layers, declaration)?;
    let changes = vec![target_change, source_change];

    let mut warnings = Vec::new();
    if target.is_shared() {
        warnings.push(format!(
            "moving {} '{}' to {} affects every project using the {} layer",
            kind.name(),
            declaration.name,
            to,
            target.label()
        ));
    }
    if declaration.source.is_shared() && declaration.source != target {
        warnings.push(format!(
            "removing {} '{}' from {} affects every project using the {} layer",
            kind.name(),
            declaration.name,
            declaration.source.label(),
            declaration.source.layer()
        ));
    }
    let requires_confirmation = declaration.source.is_shared() || target.is_shared();
    let effective_after = snapshot.effective_with(layers, &changes)?;
    Ok(ChangePlan {
        action: format!(
            "move {} '{}' from {} to {} ({})",
            kind.name(),
            declaration.name,
            declaration.source.label(),
            to,
            target.label()
        ),
        changes,
        warnings,
        requires_confirmation,
        effective_after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::model::ResolvedSetting;

    fn temp_layer(name: &str) -> (PathBuf, PathBuf, LayerFiles) {
        let root = std::env::temp_dir().join(format!(
            "sbxn-service-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let state = root.join("state");
        let workspace = root.join("workspace");
        std::fs::create_dir_all(state.join("tools")).unwrap();
        std::fs::create_dir_all(&workspace).unwrap();
        let layers = LayerFiles::new(&state, &workspace);
        (root, state, layers)
    }

    #[test]
    fn add_writes_project_mise_by_default_and_preserves_comments() {
        let (root, _state, layers) = temp_layer("add");
        std::fs::write(
            &layers.project_mise,
            "# project\n[tools]\npython = \"3.12\"\n",
        )
        .unwrap();
        let outcome = execute(
            Operation::Add {
                layer: LayerId::Project,
                kind: ItemKind::Tool,
                spec: "node@24".to_string(),
            },
            &layers,
            &mut AlwaysConfirm,
        )
        .unwrap();
        assert!(outcome.applied);
        let raw = std::fs::read_to_string(&layers.project_mise).unwrap();
        assert!(raw.contains("# project"));
        assert!(raw.contains("python = \"3.12\""));
        assert!(raw.contains("node = \"24\""));
        assert_eq!(
            outcome.plan.effective_after.tools["node"],
            ResolvedSetting {
                value: "24".to_string(),
                source: StorageId::ProjectMise,
            }
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn add_to_missing_base_uses_default_bootstrap_set() {
        let (root, _state, layers) = temp_layer("base-default");
        assert!(!layers.base.exists());
        execute(
            Operation::Add {
                layer: LayerId::Base,
                kind: ItemKind::Tool,
                spec: "jq@1.7".to_string(),
            },
            &layers,
            &mut AlwaysConfirm,
        )
        .unwrap();
        let raw = std::fs::read_to_string(&layers.base).unwrap();
        assert!(raw.contains("\"apt:git\" = \"latest\""));
        assert!(raw.contains("jq = \"1.7\""));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_requires_confirmation_and_keeps_lower_declaration_visible() {
        let (root, _state, layers) = temp_layer("remove");
        std::fs::write(&layers.base, "[tools]\nnode = \"18\"\n").unwrap();
        std::fs::write(&layers.project_mise, "[tools]\nnode = \"22\"\n").unwrap();

        let mut never = NeverConfirm;
        let outcome = execute(
            Operation::Remove {
                source: None,
                kind: ItemKind::Tool,
                spec: "node".to_string(),
            },
            &layers,
            &mut never,
        )
        .unwrap();
        assert!(!outcome.applied);
        assert!(std::fs::read_to_string(&layers.project_mise)
            .unwrap()
            .contains("\"22\""));

        let outcome = execute(
            Operation::Remove {
                source: None,
                kind: ItemKind::Tool,
                spec: "node".to_string(),
            },
            &layers,
            &mut AlwaysConfirm,
        )
        .unwrap();
        assert!(outcome.applied);
        assert_eq!(
            outcome.plan.effective_after.tools["node"],
            ResolvedSetting {
                value: "18".to_string(),
                source: StorageId::Base,
            }
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_tool_versions_entry_and_move_between_project_sources() {
        let (root, _state, layers) = temp_layer("toolversions");
        std::fs::write(
            &layers.project_tool_versions,
            "# keep\nnode 22.0.0\npython 3.12\n",
        )
        .unwrap();
        let outcome = execute(
            Operation::Move {
                from: Some(StorageId::ToolVersions),
                to: LayerId::Project,
                kind: ItemKind::Tool,
                spec: "node".to_string(),
            },
            &layers,
            &mut NeverConfirm,
        )
        .unwrap();
        assert!(outcome.applied);
        assert!(!outcome.plan.requires_confirmation);
        let tool_versions = std::fs::read_to_string(&layers.project_tool_versions).unwrap();
        assert!(tool_versions.contains("# keep"));
        assert!(tool_versions.contains("python 3.12"));
        assert!(!tool_versions.contains("node"));
        let mise = std::fs::read_to_string(&layers.project_mise).unwrap();
        assert!(mise.contains("node = \"22.0.0\""));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn move_to_shared_layer_requires_confirmation_and_detects_conflicts() {
        let (root, _state, layers) = temp_layer("move");
        std::fs::write(&layers.project_mise, "[tools]\nnode = \"22\"\n").unwrap();
        std::fs::write(&layers.profile, "[tools]\nnode = \"20\"\n").unwrap();
        let error = execute(
            Operation::Move {
                from: None,
                to: LayerId::Profile,
                kind: ItemKind::Tool,
                spec: "node".to_string(),
            },
            &layers,
            &mut AlwaysConfirm,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("already declared as '20'"), "{error}");
        assert!(std::fs::read_to_string(&layers.project_mise)
            .unwrap()
            .contains("\"22\""));

        std::fs::write(&layers.profile, "[tools]\n").unwrap();
        let plan = plan(
            Operation::Move {
                from: None,
                to: LayerId::Profile,
                kind: ItemKind::Tool,
                spec: "node".to_string(),
            },
            &layers,
        )
        .unwrap();
        assert!(plan.requires_confirmation);
        assert!(plan
            .warnings
            .iter()
            .any(|warning| warning.contains("every project")));
        let outcome = execute(
            Operation::Move {
                from: None,
                to: LayerId::Profile,
                kind: ItemKind::Tool,
                spec: "node".to_string(),
            },
            &layers,
            &mut NeverConfirm,
        )
        .unwrap();
        assert!(!outcome.applied);
        assert!(std::fs::read_to_string(&layers.project_mise)
            .unwrap()
            .contains("\"22\""));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn package_remove_warns_about_degradation() {
        let (root, _state, layers) = temp_layer("pkg");
        std::fs::write(
            &layers.base,
            "[bootstrap.packages]\n\"apt:git\" = \"latest\"\n",
        )
        .unwrap();
        let plan = plan(
            Operation::Remove {
                source: None,
                kind: ItemKind::Package,
                spec: "apt:git".to_string(),
            },
            &layers,
        )
        .unwrap();
        assert!(plan.requires_confirmation);
        assert!(plan
            .warnings
            .iter()
            .any(|warning| warning.contains("bootstrap packages") && warning.contains("degrade")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
