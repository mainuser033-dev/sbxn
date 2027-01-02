pub mod ui;

use std::collections::BTreeSet;
use std::io::{self, IsTerminal};

use clap::{Subcommand, ValueEnum};

use crate::environment::detect;
use crate::environment::model::{
    parse_item_spec, EffectiveEnvironment, ItemKind, LayerId, StorageId, Suggestion,
};
use crate::environment::service::{self, AlwaysConfirm, Operation, Outcome, StdioConfirm};
use crate::error::{Result, SbxnError};
use crate::reconcile::ProjectContext;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TargetLayerArg {
    Base,
    Profile,
    Project,
}

impl TargetLayerArg {
    pub fn to_layer(self) -> LayerId {
        match self {
            TargetLayerArg::Base => LayerId::Base,
            TargetLayerArg::Profile => LayerId::Profile,
            TargetLayerArg::Project => LayerId::Project,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SourceLayerArg {
    Base,
    Profile,
    Project,
    #[value(name = "tool-versions")]
    ToolVersions,
}

#[derive(Debug, Subcommand)]
pub enum ToolsCommand {
    /// List effective tools and packages with their sources
    List,
    /// Open the interactive tool manager
    Edit,
    /// Add or update a tool/package, or accept detected suggestions
    Add {
        /// Tool/package specifications (mise syntax) or suggestion names with --detected
        #[arg(value_name = "SPEC")]
        specs: Vec<String>,
        /// Layer to write to (default: project)
        #[arg(long, value_enum)]
        layer: Option<TargetLayerArg>,
        /// Treat specifications as bootstrap packages
        #[arg(long)]
        package: bool,
        /// Accept pending auto-detection suggestions by tool name or `all`
        #[arg(long, conflicts_with = "package")]
        detected: bool,
    },
    /// Remove a declaration from a layer after confirmation
    Remove {
        /// Tool/package specifications (mise syntax)
        #[arg(value_name = "SPEC")]
        specs: Vec<String>,
        /// Limit removal to this layer/source (default: effective declaration)
        #[arg(long, value_enum)]
        layer: Option<SourceLayerArg>,
        /// Treat specifications as bootstrap packages
        #[arg(long)]
        package: bool,
        /// Skip the interactive confirmation
        #[arg(long)]
        noconfirm: bool,
    },
    /// Move a declaration to another layer after confirmation when shared
    Move {
        /// Tool/package specifications (mise syntax)
        #[arg(value_name = "SPEC")]
        specs: Vec<String>,
        /// Destination layer
        #[arg(long, value_enum)]
        to: TargetLayerArg,
        /// Source layer/source (default: effective declaration)
        #[arg(long, value_enum)]
        from: Option<SourceLayerArg>,
        /// Treat specifications as bootstrap packages
        #[arg(long)]
        package: bool,
        /// Skip the interactive confirmation
        #[arg(long)]
        noconfirm: bool,
    },
}

pub fn run(command: ToolsCommand) -> Result<i32> {
    match command {
        ToolsCommand::List => cmd_list(),
        ToolsCommand::Edit => {
            let mut ctx = ProjectContext::load(None)?;
            ui::edit(&mut ctx)
        }
        ToolsCommand::Add {
            specs,
            layer,
            package,
            detected,
        } => cmd_add(layer, package, detected, specs),
        ToolsCommand::Remove {
            specs,
            layer,
            package,
            noconfirm,
        } => cmd_remove(layer, package, noconfirm, specs),
        ToolsCommand::Move {
            specs,
            to,
            from,
            package,
            noconfirm,
        } => cmd_move(from, to, package, noconfirm, specs),
    }
}

fn cmd_list() -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    print_environment(&ctx)?;
    Ok(0)
}

pub fn print_environment(ctx: &ProjectContext) -> Result<()> {
    let effective = service::current_effective(&ctx.layers)?;
    print_environment_values(&effective);
    let scan = pending_suggestions(ctx, &effective);
    for warning in &scan.warnings {
        println!("warning: {warning}");
    }
    if !scan.suggestions.is_empty() {
        println!("suggestions:");
        for suggestion in &scan.suggestions {
            println!("  {}", suggestion.line());
        }
    }
    Ok(())
}

pub fn print_environment_values(effective: &EffectiveEnvironment) {
    println!("tools:");
    let tools = effective.lines(ItemKind::Tool);
    if tools.is_empty() {
        println!("  (none)");
    } else {
        for line in tools {
            println!("  {line}");
        }
    }
    println!("packages:");
    let packages = effective.lines(ItemKind::Package);
    if packages.is_empty() {
        println!("  (none)");
    } else {
        for line in packages {
            println!("  {line}");
        }
    }
}

pub fn pending_suggestions(
    ctx: &ProjectContext,
    effective: &EffectiveEnvironment,
) -> detect::SuggestionScan {
    detect::pending_suggestions(&ctx.workspace, effective)
}

fn cmd_add(
    layer: Option<TargetLayerArg>,
    package: bool,
    detected: bool,
    specs: Vec<String>,
) -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    let layer = layer.unwrap_or(TargetLayerArg::Project).to_layer();
    if detected {
        return accept_detected(&ctx, layer, specs);
    }
    if specs.is_empty() {
        return Err(SbxnError::new(
            "provide at least one tool/package specification or use --detected",
        ));
    }
    let kind = if package {
        ItemKind::Package
    } else {
        ItemKind::Tool
    };
    for spec in &specs {
        parse_item_spec(kind, spec)?;
    }
    for spec in specs {
        let outcome = service::execute(
            Operation::Add { layer, kind, spec },
            &ctx.layers,
            &mut AlwaysConfirm,
        )?;
        print_outcome(&outcome);
    }
    Ok(0)
}

fn accept_detected(ctx: &ProjectContext, layer: LayerId, specs: Vec<String>) -> Result<i32> {
    if layer == LayerId::Base {
        return Err(SbxnError::new(
            "auto-detection suggestions can only be written to the project or profile layer",
        ));
    }
    let effective = service::current_effective(&ctx.layers)?;
    let scan = pending_suggestions(ctx, &effective);
    for warning in &scan.warnings {
        println!("warning: {warning}");
    }
    let pending = scan.suggestions;
    let accept_all = specs.is_empty() || specs.iter().any(|spec| spec == "all");
    let requested: BTreeSet<&str> = specs
        .iter()
        .map(String::as_str)
        .filter(|name| *name != "all")
        .collect();

    let selected: Vec<Suggestion> = pending
        .into_iter()
        .filter(|suggestion| accept_all || requested.contains(suggestion.tool.as_str()))
        .collect();
    if !accept_all {
        for name in &requested {
            if !selected.iter().any(|suggestion| suggestion.tool == *name) {
                return Err(SbxnError::new(format!(
                    "no pending auto-detection suggestion for '{name}'"
                )));
            }
        }
    }
    if selected.is_empty() {
        println!("no pending auto-detection suggestions");
        return Ok(0);
    }

    for suggestion in selected {
        let spec = format!("{}@{}", suggestion.tool, suggestion.version);
        let outcome = service::execute(
            Operation::Add {
                layer,
                kind: ItemKind::Tool,
                spec,
            },
            &ctx.layers,
            &mut AlwaysConfirm,
        )?;
        print_outcome(&outcome);
    }
    Ok(0)
}

fn cmd_remove(
    layer: Option<SourceLayerArg>,
    package: bool,
    noconfirm: bool,
    specs: Vec<String>,
) -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    if specs.is_empty() {
        return Err(SbxnError::new(
            "provide at least one specification to remove",
        ));
    }
    let kind = if package {
        ItemKind::Package
    } else {
        ItemKind::Tool
    };
    let mut operations = Vec::with_capacity(specs.len());
    for spec in specs {
        let source = match layer {
            Some(selector) => Some(source_for_selector(&ctx, selector, kind, &spec)?),
            None => None,
        };
        operations.push(Operation::Remove { source, kind, spec });
    }
    let operations = preflight(&ctx, operations, noconfirm)?;
    execute_confirmed(&ctx, operations, noconfirm)
}

fn cmd_move(
    from: Option<SourceLayerArg>,
    to: TargetLayerArg,
    package: bool,
    noconfirm: bool,
    specs: Vec<String>,
) -> Result<i32> {
    let ctx = ProjectContext::load(None)?;
    if specs.is_empty() {
        return Err(SbxnError::new("provide at least one specification to move"));
    }
    let kind = if package {
        ItemKind::Package
    } else {
        ItemKind::Tool
    };
    let to = to.to_layer();
    let mut operations = Vec::with_capacity(specs.len());
    for spec in specs {
        let source = match from {
            Some(selector) => Some(source_for_selector(&ctx, selector, kind, &spec)?),
            None => None,
        };
        operations.push(Operation::Move {
            from: source,
            to,
            kind,
            spec,
        });
    }
    let operations = preflight(&ctx, operations, noconfirm)?;
    execute_confirmed(&ctx, operations, noconfirm)
}

fn preflight(
    ctx: &ProjectContext,
    operations: Vec<Operation>,
    noconfirm: bool,
) -> Result<Vec<Operation>> {
    let mut needs_confirmation = false;
    let mut warnings = Vec::new();
    for operation in &operations {
        let plan = service::plan(operation.clone(), &ctx.layers)?;
        if plan.requires_confirmation && !plan.changes.is_empty() {
            needs_confirmation = true;
            warnings.extend(plan.warnings.iter().cloned());
        }
    }
    if needs_confirmation && !noconfirm && !is_interactive() {
        let warnings = if warnings.is_empty() {
            String::new()
        } else {
            format!(": {}", warnings.join("; "))
        };
        return Err(SbxnError::new(format!(
            "confirmation required{warnings}; re-run with --noconfirm to apply non-interactively"
        )));
    }
    Ok(operations)
}

fn execute_confirmed(
    ctx: &ProjectContext,
    operations: Vec<Operation>,
    noconfirm: bool,
) -> Result<i32> {
    for operation in operations {
        let outcome = if noconfirm {
            service::execute(operation, &ctx.layers, &mut AlwaysConfirm)?
        } else {
            service::execute(operation, &ctx.layers, &mut StdioConfirm)?
        };
        print_outcome(&outcome);
    }
    Ok(0)
}

fn is_interactive() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

fn source_for_selector(
    ctx: &ProjectContext,
    selector: SourceLayerArg,
    kind: ItemKind,
    spec: &str,
) -> Result<StorageId> {
    let parsed = parse_item_spec(kind, spec)?;
    let declarations = service::all_declarations(&ctx.layers)?;
    let candidates: &[StorageId] = match selector {
        SourceLayerArg::Base => &[StorageId::Base],
        SourceLayerArg::Profile => &[StorageId::Profile],
        SourceLayerArg::Project => &[StorageId::ProjectMise, StorageId::ToolVersions],
        SourceLayerArg::ToolVersions => &[StorageId::ToolVersions],
    };
    for source in candidates {
        let found = declarations.iter().rev().any(|declaration| {
            declaration.kind == kind
                && declaration.name == parsed.name
                && declaration.source == *source
                && parsed
                    .version
                    .as_deref()
                    .is_none_or(|version| declaration.value == version)
        });
        if found {
            return Ok(*source);
        }
    }
    let selector_name = match selector {
        SourceLayerArg::Base => "base",
        SourceLayerArg::Profile => "profile",
        SourceLayerArg::Project => "project",
        SourceLayerArg::ToolVersions => ".tool-versions",
    };
    Err(SbxnError::new(format!(
        "{} '{}' is not declared in {}",
        kind.name(),
        parsed.name,
        selector_name
    )))
}

pub fn print_outcome(outcome: &Outcome) {
    if outcome.applied {
        println!("{}", outcome.plan.action);
    } else {
        println!("cancelled; no files changed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::environment::LayerFiles;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_context(name: &str) -> (std::path::PathBuf, ProjectContext) {
        let root = std::env::temp_dir().join(format!(
            "sbxn-tools-{name}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        let workspace = root.join("workspace");
        let state_dir = root.join("state");
        fs::create_dir_all(&workspace).unwrap();
        fs::create_dir_all(&state_dir).unwrap();
        let ctx = ProjectContext {
            layers: LayerFiles::new(&state_dir, &workspace),
            workspace,
            state_dir,
            project_id: "test-project".to_string(),
            instance: "default".to_string(),
            config: Config::default(),
            kb: None,
        };
        (root, ctx)
    }

    #[test]
    fn pending_suggestions_include_versions_and_manifests_without_state() {
        let (root, ctx) = test_context("suggestions");
        fs::write(ctx.workspace.join("package.json"), "{}\n").unwrap();
        fs::write(ctx.workspace.join(".python-version"), "3.12.4\n").unwrap();
        let effective = service::current_effective(&ctx.layers).unwrap();
        let scan = pending_suggestions(&ctx, &effective);
        assert!(scan.warnings.is_empty(), "{:?}", scan.warnings);
        assert!(scan.suggestions.iter().any(|s| s.tool == "node"));
        assert!(scan.suggestions.iter().any(|s| s.tool == "python"));
        assert!(!root.join("state").join("projects").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn broken_version_file_produces_warning_and_keeps_other_suggestions() {
        let (root, ctx) = test_context("broken");
        fs::write(ctx.workspace.join("rust-toolchain.toml"), "not = [toml\n").unwrap();
        fs::write(ctx.workspace.join(".python-version"), "3.12.4\n").unwrap();
        let effective = service::current_effective(&ctx.layers).unwrap();
        let scan = pending_suggestions(&ctx, &effective);
        assert!(scan
            .warnings
            .iter()
            .any(|w| w.contains("cannot detect rust")));
        assert!(scan.suggestions.iter().any(|s| s.tool == "python"));
        let _ = fs::remove_dir_all(&root);
    }
}
