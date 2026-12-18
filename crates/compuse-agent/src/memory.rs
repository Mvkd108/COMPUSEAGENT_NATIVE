use std::collections::VecDeque;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::observation::{ElementRef, Snapshot};
use crate::plan::{Command, Direction};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetSignature {
    pub role: String,
    pub name: String,
    pub occurrence: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum StoredAction {
    Invoke,
    Focus,
    Toggle,
    Expand,
    Collapse,
    Select,
    ScrollIntoView,
    Scroll {
        direction: Direction,
    },
    SetValue {
        text: String,
    },
    Key {
        keys: String,
    },
    Navigate {
        url: String,
    },
    Tool {
        name: String,
        args: String,
    },
    ClickPoint {
        x: u16,
        y: u16,
    },
    Drag {
        from_x: u16,
        from_y: u16,
        to_x: u16,
        to_y: u16,
    },
    SwitchApp {
        app: String,
    },
    TypeText {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeStep {
    pub action: StoredAction,
    pub target: Option<TargetSignature>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    pub task: String,
    pub application: String,
    pub steps: Vec<RecipeStep>,
    pub successes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeBook {
    recipes: Vec<Recipe>,
}

pub fn normalize_task(task: &str) -> String {
    task.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn find_whole_phrase(haystack: &str, needle: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let mut offset = 0;
    while let Some(rel) = haystack[offset..].find(needle) {
        let start = offset + rel;
        let end = start + needle.len();
        let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return Some(start);
        }
        offset = start + 1;
    }
    None
}

fn adapt_recipe(recipe: &Recipe, new_task: &str) -> Option<Recipe> {
    let mut slot_values: Vec<(usize, String)> = Vec::new();
    for step in &recipe.steps {
        if let StoredAction::SetValue { text } = &step.action {
            let needle = normalize_task(text);
            if needle.len() >= 3
                && let Some(pos) = find_whole_phrase(&recipe.task, &needle)
                && !slot_values.iter().any(|(_, existing)| existing == &needle)
            {
                slot_values.push((pos, needle));
            }
        }
    }
    if slot_values.is_empty() {
        return None;
    }
    slot_values.sort_by_key(|(pos, _)| *pos);

    let mut literals: Vec<&str> = Vec::new();
    let mut cursor = 0usize;
    for (pos, value) in &slot_values {
        if *pos < cursor {
            return None;
        }
        literals.push(&recipe.task[cursor..*pos]);
        cursor = *pos + value.len();
    }
    literals.push(&recipe.task[cursor..]);
    let fixed_len: usize = literals.iter().map(|part| part.trim().len()).sum();
    if fixed_len < 8 {
        return None;
    }

    let mut replacements: Vec<(String, String)> = Vec::new();
    let mut rest = new_task;
    if !rest.starts_with(literals[0]) {
        return None;
    }
    rest = &rest[literals[0].len()..];
    for (index, (_, old_val)) in slot_values.iter().enumerate() {
        let next_literal = literals[index + 1];
        let captured = if next_literal.is_empty() {
            let value = rest;
            rest = "";
            value
        } else {
            let end = rest.find(next_literal)?;
            let value = &rest[..end];
            rest = &rest[end + next_literal.len()..];
            value
        };
        if captured.is_empty() {
            return None;
        }
        replacements.push((old_val.clone(), captured.to_owned()));
    }
    if !rest.is_empty() {
        return None;
    }

    let adapted_steps: Vec<RecipeStep> = recipe
        .steps
        .iter()
        .map(|step| match &step.action {
            StoredAction::SetValue { text } => {
                let norm = normalize_task(text);
                let replaced = replacements
                    .iter()
                    .find(|(old, _)| *old == norm)
                    .map_or_else(|| text.clone(), |(_, new_val)| new_val.clone());
                RecipeStep {
                    action: StoredAction::SetValue { text: replaced },
                    target: step.target.clone(),
                }
            }
            _ => step.clone(),
        })
        .collect();

    Some(Recipe {
        task: new_task.to_owned(),
        application: recipe.application.clone(),
        steps: adapted_steps,
        successes: recipe.successes,
    })
}

impl RecipeBook {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        Self::load_with(path, |bytes| Ok(bytes.to_vec()))
    }

    pub fn load_with(
        path: &Path,
        decode: impl FnOnce(&[u8]) -> std::io::Result<Vec<u8>>,
    ) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(raw) => {
                let plain = decode(&raw)?;
                serde_json::from_slice(&plain).map_err(std::io::Error::other)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        self.save_with(path, |bytes| Ok(bytes.to_vec()))
    }

    pub fn save_with(
        &self,
        path: &Path,
        encode: impl FnOnce(&[u8]) -> std::io::Result<Vec<u8>>,
    ) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let bytes = encode(format!("{text}\n").as_bytes())?;
        let staging = path.with_extension("partial");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&staging)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&staging, path)
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn find(&self, task: &str, application: &str) -> Option<&Recipe> {
        let task = normalize_task(task);
        let application = application.to_lowercase();
        self.recipes
            .iter()
            .find(|recipe| recipe.task == task && recipe.application == application)
    }

    pub fn match_recipe(&self, task: &str, application: &str) -> Option<Recipe> {
        if let Some(exact) = self.find(task, application) {
            return Some(exact.clone());
        }
        let target_norm = normalize_task(task);
        let app_lower = application.to_lowercase();
        for recipe in &self.recipes {
            if recipe.application != app_lower {
                continue;
            }
            if let Some(adapted) = adapt_recipe(recipe, &target_norm) {
                return Some(adapted);
            }
        }
        None
    }

    pub fn record(&mut self, task: &str, application: &str, steps: Vec<RecipeStep>) {
        let task = normalize_task(task);
        let application = application.to_lowercase();
        match self
            .recipes
            .iter_mut()
            .find(|recipe| recipe.task == task && recipe.application == application)
        {
            Some(recipe) if recipe.steps == steps => recipe.successes += 1,
            Some(recipe) => {
                recipe.steps = steps;
                recipe.successes = 1;
            }
            None => self.recipes.push(Recipe {
                task,
                application,
                steps,
                successes: 1,
            }),
        }
    }

    pub fn reinforce(&mut self, task: &str, application: &str) {
        let task = normalize_task(task);
        let application = application.to_lowercase();
        if let Some(recipe) = self
            .recipes
            .iter_mut()
            .find(|recipe| recipe.task == task && recipe.application == application)
        {
            recipe.successes += 1;
        }
    }
}

pub(crate) fn stored(command: &Command) -> StoredAction {
    match command {
        Command::Invoke => StoredAction::Invoke,
        Command::Focus => StoredAction::Focus,
        Command::Toggle => StoredAction::Toggle,
        Command::Expand => StoredAction::Expand,
        Command::Collapse => StoredAction::Collapse,
        Command::Select => StoredAction::Select,
        Command::ScrollIntoView => StoredAction::ScrollIntoView,
        Command::Scroll(direction) => StoredAction::Scroll {
            direction: *direction,
        },
        Command::SetValue(text) => StoredAction::SetValue { text: text.clone() },
        Command::Key(chord) => StoredAction::Key {
            keys: chord.to_string(),
        },
        Command::Navigate(url) => StoredAction::Navigate { url: url.clone() },
        Command::Tool { name, args } => StoredAction::Tool {
            name: name.clone(),
            args: args.clone(),
        },
        Command::ClickPoint { x, y } => StoredAction::ClickPoint { x: *x, y: *y },
        Command::Drag {
            from_x,
            from_y,
            to_x,
            to_y,
        } => StoredAction::Drag {
            from_x: *from_x,
            from_y: *from_y,
            to_x: *to_x,
            to_y: *to_y,
        },
        Command::SwitchApp(app) => StoredAction::SwitchApp { app: app.clone() },
        Command::TypeText(text) => StoredAction::TypeText { text: text.clone() },
    }
}

pub(crate) fn signature(snapshot: &Snapshot, reference: ElementRef) -> Option<TargetSignature> {
    let target = snapshot.element(reference)?;
    let occurrence = snapshot
        .elements()
        .iter()
        .take_while(|element| element.reference != reference)
        .filter(|element| {
            element.raw.role == target.raw.role && element.raw.name == target.raw.name
        })
        .count();
    Some(TargetSignature {
        role: target.raw.role.as_str().to_owned(),
        name: target.raw.name.clone(),
        occurrence: u32::try_from(occurrence).ok()?,
    })
}

fn resolve(snapshot: &Snapshot, signature: &TargetSignature) -> Option<ElementRef> {
    snapshot
        .elements()
        .iter()
        .filter(|element| {
            element.raw.role.as_str() == signature.role && element.raw.name == signature.name
        })
        .nth(usize::try_from(signature.occurrence).ok()?)
        .map(|element| element.reference)
}

pub(crate) struct Replay {
    steps: VecDeque<RecipeStep>,
}

impl Replay {
    pub(crate) fn new(recipe: &Recipe) -> Self {
        Self {
            steps: recipe.steps.iter().cloned().collect(),
        }
    }

    pub(crate) fn next_reply(&mut self, snapshot: &Snapshot) -> Option<String> {
        let header = |status: &str, actions: Vec<Value>| {
            json!({"snapshot": snapshot.id().to_string(), "status": status, "actions": actions})
                .to_string()
        };
        let Some(step) = self.steps.pop_front() else {
            return Some(header("done", vec![]));
        };
        let mut action = serde_json::to_value(&step.action).ok()?;
        if let Some(signature) = &step.target {
            action["ref"] = json!(resolve(snapshot, signature)?.to_string());
        }
        Some(header("continue", vec![action]))
    }
}
