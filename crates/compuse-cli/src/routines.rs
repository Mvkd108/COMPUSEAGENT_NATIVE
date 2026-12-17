use std::path::{Path, PathBuf};

use compuse_agent::{Recipe, StoredAction};

use crate::args::Arguments;
use crate::sessions::data_directory;
use crate::storage;

fn memory_path(arguments: &Arguments) -> Result<PathBuf, String> {
    if let Some(path) = arguments.value("memory") {
        return Ok(PathBuf::from(path));
    }
    data_directory()
        .map(|dir| dir.join("memory.json"))
        .ok_or_else(|| "cannot find a data directory; pass --memory FILE".to_owned())
}

fn sanitize_recipe(recipe: &Recipe) -> Recipe {
    let mut clean = recipe.clone();
    clean.task = compuse_switchboard::redact(&clean.task);
    for step in &mut clean.steps {
        match &mut step.action {
            StoredAction::SetValue { text } => {
                *text = compuse_switchboard::redact(text);
            }
            StoredAction::Tool { args, .. } => {
                *args = compuse_switchboard::redact(args);
            }
            _ => {}
        }
    }
    clean
}

pub fn run(arguments: &Arguments) -> Result<(), String> {
    let path = memory_path(arguments)?;
    match arguments.positional.first().map(String::as_str) {
        Some("list") | None => list(&path),
        Some("discover") => discover(&path),
        Some("export") => {
            let out = arguments
                .positional
                .get(1)
                .ok_or("usage: compuse routines export <file.json>")?;
            export_pack(&path, Path::new(out))
        }
        Some("export-jsonl") => {
            let out = arguments
                .positional
                .get(1)
                .ok_or("usage: compuse routines export-jsonl <file.jsonl>")?;
            export_training_jsonl(&path, Path::new(out))
        }
        Some("import") => {
            let src = arguments
                .positional
                .get(1)
                .ok_or("usage: compuse routines import <file.json>")?;
            import_pack(&path, Path::new(src))
        }
        Some(other) => Err(format!(
            "unknown routines subcommand {other}; use list, discover, export, export-jsonl, or import"
        )),
    }
}

fn list(path: &Path) -> Result<(), String> {
    let book = storage::load_recipes(path).map_err(|error| error.to_string())?;
    if book.recipes().is_empty() {
        println!("No learned routines yet. Run tasks with --memory to record 0 ms recipes.");
        return Ok(());
    }
    for recipe in book.recipes() {
        println!(
            "{:<18} {:>2} step(s)  {:>3}x  {}",
            recipe.application,
            recipe.steps.len(),
            recipe.successes,
            recipe.task
        );
    }
    Ok(())
}

fn discover(path: &Path) -> Result<(), String> {
    let book = storage::load_recipes(path).map_err(|error| error.to_string())?;
    let mut repeated: Vec<&Recipe> = book
        .recipes()
        .iter()
        .filter(|recipe| recipe.successes >= 2)
        .collect();
    repeated.sort_by_key(|b| std::cmp::Reverse(b.successes));
    if repeated.is_empty() {
        println!("No recurring routines (2+ runs) discovered yet.");
        return Ok(());
    }
    println!("Discovered recurring routines (replayed locally in 0 ms / 0 tokens):");
    for recipe in repeated {
        let saved_calls = recipe.successes.saturating_sub(1) * 2;
        println!(
            "  [{}] \"{}\" ({} runs, ~{} model calls saved)",
            recipe.application, recipe.task, recipe.successes, saved_calls
        );
    }
    Ok(())
}

fn export_pack(memory: &Path, out: &Path) -> Result<(), String> {
    let book = storage::load_recipes(memory).map_err(|error| error.to_string())?;
    let clean: Vec<Recipe> = book.recipes().iter().map(sanitize_recipe).collect();
    let json = serde_json::to_string_pretty(&clean).map_err(|error| error.to_string())?;
    std::fs::write(out, format!("{json}\n")).map_err(|error| error.to_string())?;
    println!(
        "Exported {} redacted routine(s) to {}",
        clean.len(),
        out.display()
    );
    Ok(())
}

fn export_training_jsonl(memory: &Path, out: &Path) -> Result<(), String> {
    let book = storage::load_recipes(memory).map_err(|error| error.to_string())?;
    let mut lines = Vec::new();
    for recipe in book.recipes() {
        let clean = sanitize_recipe(recipe);
        let record = serde_json::json!({
            "messages": [
                {
                    "role": "system",
                    "content": "You are Compuse-Tiny, a Windows desktop computer-use planner. Emit strict JSON action steps."
                },
                {
                    "role": "user",
                    "content": format!("app: {}\ntask: {}", clean.application, clean.task)
                },
                {
                    "role": "assistant",
                    "content": serde_json::to_string(&clean.steps).map_err(|error| error.to_string())?
                }
            ],
            "application": clean.application,
            "verified_successes": clean.successes,
        });
        lines.push(serde_json::to_string(&record).map_err(|error| error.to_string())?);
    }
    let body = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    std::fs::write(out, body).map_err(|error| error.to_string())?;
    println!(
        "Exported {} redacted training example(s) to {}",
        lines.len(),
        out.display()
    );
    Ok(())
}

fn import_pack(memory: &Path, src: &Path) -> Result<(), String> {
    let raw = std::fs::read_to_string(src).map_err(|error| error.to_string())?;
    let incoming: Vec<Recipe> = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let mut book = storage::load_recipes(memory).map_err(|error| error.to_string())?;
    for recipe in &incoming {
        let clean = sanitize_recipe(recipe);
        book.record(&clean.task, &clean.application, clean.steps);
    }
    storage::save_recipes(&book, memory).map_err(|error| error.to_string())?;
    println!(
        "Imported {} routine(s) into {} (safety gates remain active on replay).",
        incoming.len(),
        memory.display()
    );
    Ok(())
}
