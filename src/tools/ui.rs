use std::io::{self, IsTerminal, Write};

use crate::environment::model::{Declaration, EffectiveEnvironment, ItemKind, LayerId, Suggestion};
use crate::environment::service::{self, AlwaysConfirm, StdioConfirm};
use crate::error::{Result, SbxnError};
use crate::reconcile::ProjectContext;

use super::{pending_suggestions, print_outcome};

enum Flow {
    Continue,
    Exit,
}

pub fn edit(ctx: &mut ProjectContext) -> Result<i32> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(SbxnError::new(
            "the interactive manager requires a terminal; use sbxn tools list/add/remove/move",
        ));
    }
    loop {
        match main_menu(ctx)? {
            Flow::Continue => {}
            Flow::Exit => return Ok(0),
        }
    }
}

fn main_menu(ctx: &mut ProjectContext) -> Result<Flow> {
    println!();
    println!("sbxn tools manager");
    show_header(ctx)?;
    println!("1) Add tool or package");
    println!("2) Remove declaration");
    println!("3) Move declaration");
    println!("4) Review suggestions");
    println!("5) Show all declarations");
    println!("0) Quit");
    let Some(choice) = prompt_line("Choose [0-5]: ")? else {
        return Ok(Flow::Exit);
    };
    match choice.as_str() {
        "0" => Ok(Flow::Exit),
        "" => Ok(Flow::Continue),
        "1" => {
            add_flow(ctx)?;
            Ok(Flow::Continue)
        }
        "2" => {
            remove_flow(ctx)?;
            Ok(Flow::Continue)
        }
        "3" => {
            move_flow(ctx)?;
            Ok(Flow::Continue)
        }
        "4" => {
            suggestions_flow(ctx)?;
            Ok(Flow::Continue)
        }
        "5" => {
            declarations_flow(ctx)?;
            Ok(Flow::Continue)
        }
        _ => {
            println!("Unknown choice.");
            Ok(Flow::Continue)
        }
    }
}

fn show_header(ctx: &ProjectContext) -> Result<()> {
    let effective = service::current_effective(&ctx.layers)?;
    print_environment_values(&effective);
    let scan = pending_suggestions(ctx, &effective);
    for warning in &scan.warnings {
        println!("warning: {warning}");
    }
    if !scan.suggestions.is_empty() {
        println!("pending suggestions:");
        for suggestion in &scan.suggestions {
            println!("  {}", suggestion.line());
        }
    }
    Ok(())
}

fn print_environment_values(effective: &EffectiveEnvironment) {
    println!("tools:");
    print_lines(&effective.lines(ItemKind::Tool));
    println!("packages:");
    print_lines(&effective.lines(ItemKind::Package));
}

fn print_lines(lines: &[String]) {
    if lines.is_empty() {
        println!("  (none)");
    } else {
        for line in lines {
            println!("  {line}");
        }
    }
}

fn add_flow(ctx: &ProjectContext) -> Result<()> {
    let Some(kind_input) = prompt_line("Item type [tool/package] (tool): ")? else {
        return Ok(());
    };
    let kind = match parse_kind(&kind_input) {
        Ok(kind) => kind,
        Err(error) => {
            println!("error: {error}");
            return Ok(());
        }
    };
    let Some(layer_input) = prompt_line("Target layer [project/profile/base] (project): ")? else {
        return Ok(());
    };
    let layer = match parse_target_layer(&layer_input, LayerId::Project) {
        Ok(layer) => layer,
        Err(error) => {
            println!("error: {error}");
            return Ok(());
        }
    };
    let hint = match kind {
        ItemKind::Tool => "Tool specification (for example node@24): ",
        ItemKind::Package => "Package specification (for example apt:git@latest): ",
    };
    let Some(spec) = prompt_line(hint)? else {
        return Ok(());
    };
    if spec.is_empty() {
        println!("No changes made.");
        return Ok(());
    }
    match service::execute(
        service::Operation::Add { layer, kind, spec },
        &ctx.layers,
        &mut AlwaysConfirm,
    ) {
        Ok(outcome) => print_outcome(&outcome),
        Err(error) => println!("error: {error}"),
    }
    Ok(())
}

fn remove_flow(ctx: &ProjectContext) -> Result<()> {
    let Some(declaration) = pick_declaration(ctx, "Select declaration to remove")? else {
        return Ok(());
    };
    match service::execute(
        service::Operation::Remove {
            source: Some(declaration.source),
            kind: declaration.kind,
            spec: declaration.name.clone(),
        },
        &ctx.layers,
        &mut StdioConfirm,
    ) {
        Ok(outcome) => {
            print_outcome(&outcome);
            print_effective_fallback(&outcome, &declaration);
        }
        Err(error) => println!("error: {error}"),
    }
    Ok(())
}

fn move_flow(ctx: &ProjectContext) -> Result<()> {
    let Some(declaration) = pick_declaration(ctx, "Select declaration to move")? else {
        return Ok(());
    };
    let default_target = match declaration.source.layer() {
        LayerId::Project => LayerId::Profile,
        LayerId::Base | LayerId::Profile => LayerId::Project,
    };
    let default_label = default_target.name();
    let Some(layer_input) = prompt_line(&format!(
        "Target layer [project/profile/base] ({default_label}): "
    ))?
    else {
        return Ok(());
    };
    let target = match parse_target_layer(&layer_input, default_target) {
        Ok(target) => target,
        Err(error) => {
            println!("error: {error}");
            return Ok(());
        }
    };
    match service::execute(
        service::Operation::Move {
            from: Some(declaration.source),
            to: target,
            kind: declaration.kind,
            spec: declaration.name.clone(),
        },
        &ctx.layers,
        &mut StdioConfirm,
    ) {
        Ok(outcome) => {
            print_outcome(&outcome);
            print_effective_fallback(&outcome, &declaration);
        }
        Err(error) => println!("error: {error}"),
    }
    Ok(())
}

fn declarations_flow(ctx: &ProjectContext) -> Result<()> {
    let declarations = service::all_declarations(&ctx.layers)?;
    if declarations.is_empty() {
        println!("No declarations found.");
        return Ok(());
    }
    for (index, declaration) in declarations.iter().enumerate() {
        print_declaration(index + 1, declaration);
    }
    Ok(())
}

fn pick_declaration(ctx: &ProjectContext, prompt: &str) -> Result<Option<Declaration>> {
    let declarations = service::all_declarations(&ctx.layers)?;
    if declarations.is_empty() {
        println!("No declarations found.");
        return Ok(None);
    }
    for (index, declaration) in declarations.iter().enumerate() {
        print_declaration(index + 1, declaration);
    }
    let Some(input) = prompt_line(&format!("{prompt} [number or 0 to cancel]: "))? else {
        return Ok(None);
    };
    if input == "0" {
        return Ok(None);
    }
    match input.parse::<usize>() {
        Ok(number) if (1..=declarations.len()).contains(&number) => {
            Ok(Some(declarations[number - 1].clone()))
        }
        _ => {
            println!("Invalid selection.");
            Ok(None)
        }
    }
}

fn print_declaration(index: usize, declaration: &Declaration) {
    println!(
        "{index}. {} {} = {} — {} ({})",
        declaration.kind,
        declaration.name,
        declaration.value,
        declaration.source.label(),
        declaration.source.layer()
    );
}

fn print_effective_fallback(outcome: &service::Outcome, declaration: &Declaration) {
    if !outcome.applied {
        return;
    }
    match outcome
        .plan
        .effective_after
        .settings(declaration.kind)
        .get(&declaration.name)
    {
        Some(setting) => println!("effective: {}", setting.line(&declaration.name)),
        None => println!("effective: removed"),
    }
}

fn suggestions_flow(ctx: &ProjectContext) -> Result<()> {
    loop {
        let effective = service::current_effective(&ctx.layers)?;
        let scan = pending_suggestions(ctx, &effective);
        for warning in &scan.warnings {
            println!("warning: {warning}");
        }
        let pending = scan.suggestions;
        if pending.is_empty() {
            println!("No pending auto-detection suggestions.");
            return Ok(());
        }
        println!("Pending suggestions:");
        for (index, suggestion) in pending.iter().enumerate() {
            println!("{}. {}", index + 1, suggestion.line());
        }
        println!("1) Accept one");
        println!("2) Accept all");
        println!("0) Back");
        let Some(choice) = prompt_line("Choose [0-2]: ")? else {
            return Ok(());
        };
        match choice.as_str() {
            "0" => return Ok(()),
            "" => continue,
            "1" => {
                if let Some(suggestion) = pick_suggestion(&pending)? {
                    accept_suggestions(ctx, &[suggestion])?;
                }
            }
            "2" => accept_suggestions(ctx, &pending)?,
            _ => println!("Unknown choice."),
        }
    }
}

fn pick_suggestion(pending: &[Suggestion]) -> Result<Option<Suggestion>> {
    let Some(input) = prompt_line("Suggestion number [0 to cancel]: ")? else {
        return Ok(None);
    };
    if input == "0" {
        return Ok(None);
    }
    match input.parse::<usize>() {
        Ok(number) if (1..=pending.len()).contains(&number) => {
            Ok(Some(pending[number - 1].clone()))
        }
        _ => {
            println!("Invalid selection.");
            Ok(None)
        }
    }
}

fn accept_suggestions(ctx: &ProjectContext, suggestions: &[Suggestion]) -> Result<()> {
    let Some(layer_input) = prompt_line("Target layer [project/profile] (project): ")? else {
        return Ok(());
    };
    let layer = match parse_target_layer(&layer_input, LayerId::Project) {
        Ok(LayerId::Base) => {
            println!("error: auto-detection suggestions can only be written to project or profile");
            return Ok(());
        }
        Ok(layer) => layer,
        Err(error) => {
            println!("error: {error}");
            return Ok(());
        }
    };
    for suggestion in suggestions {
        let spec = format!("{}@{}", suggestion.tool, suggestion.version);
        match service::execute(
            service::Operation::Add {
                layer,
                kind: ItemKind::Tool,
                spec,
            },
            &ctx.layers,
            &mut AlwaysConfirm,
        ) {
            Ok(outcome) => print_outcome(&outcome),
            Err(error) => {
                println!("error: {error}");
                break;
            }
        }
    }
    Ok(())
}

fn parse_kind(input: &str) -> Result<ItemKind> {
    match input.trim().to_ascii_lowercase().as_str() {
        "" | "t" | "tool" => Ok(ItemKind::Tool),
        "p" | "package" => Ok(ItemKind::Package),
        other => Err(SbxnError::new(format!(
            "unknown item type '{other}'; use tool or package"
        ))),
    }
}

fn parse_target_layer(input: &str, default: LayerId) -> Result<LayerId> {
    match input.trim().to_ascii_lowercase().as_str() {
        "" => Ok(default),
        "base" => Ok(LayerId::Base),
        "profile" => Ok(LayerId::Profile),
        "project" => Ok(LayerId::Project),
        other => Err(SbxnError::new(format!(
            "unknown layer '{other}'; use project, profile, or base"
        ))),
    }
}

pub(super) fn prompt_line(prompt: &str) -> Result<Option<String>> {
    print!("{prompt}");
    io::stdout()
        .flush()
        .map_err(|error| SbxnError::new(format!("cannot write prompt: {error}")))?;
    let mut line = String::new();
    let read = io::stdin()
        .read_line(&mut line)
        .map_err(|error| SbxnError::new(format!("cannot read input: {error}")))?;
    if read == 0 {
        return Ok(None);
    }
    Ok(Some(line.trim().to_string()))
}
