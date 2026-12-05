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
    Scroll { direction: Direction },
    SetValue { text: String },
    Key { keys: String },
    Navigate { url: String },
    Tool { name: String, args: String },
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<String>,
}

pub const MIN_SLOT_CHARS: usize = 2;
pub const MAX_SLOT_CHARS: usize = 256;
pub const MIN_TEMPLATE_LITERAL_CHARS: usize = 8;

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

impl RecipeBook {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(std::io::Error::other),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let staging = path.with_extension("partial");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&staging)?;
        std::io::Write::write_all(&mut file, format!("{text}\n").as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&staging, path)
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn find(&self, task: &str, application: &str) -> Option<Recipe> {
        let (index, values) = self.locate(task, application)?;
        let recipe = &self.recipes[index];
        if values.is_empty() {
            return Some(recipe.clone());
        }
        Some(Recipe {
            task: normalize_task(task),
            application: recipe.application.clone(),
            steps: bind(&recipe.steps, &recipe.slots, &values),
            successes: recipe.successes,
            slots: values,
        })
    }

    fn locate(&self, task: &str, application: &str) -> Option<(usize, Vec<String>)> {
        let normalized = normalize_task(task);
        let application = application.to_lowercase();
        if let Some(index) = self
            .recipes
            .iter()
            .position(|recipe| recipe.task == normalized && recipe.application == application)
        {
            return Some((index, Vec::new()));
        }
        self.recipes
            .iter()
            .enumerate()
            .filter(|(_, recipe)| recipe.application == application && !recipe.slots.is_empty())
            .find_map(|(index, recipe)| {
                let values = match_template(&recipe.task, &recipe.slots, task)?;
                (values != recipe.slots).then_some((index, values))
            })
    }

    pub fn record(&mut self, task: &str, application: &str, steps: Vec<RecipeStep>) {
        let original = task;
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
            None => {
                let slots = slots_of(original, &task, &steps);
                self.recipes.push(Recipe {
                    task,
                    application,
                    steps,
                    successes: 1,
                    slots,
                });
            }
        }
    }

    pub fn reinforce(&mut self, task: &str, application: &str) {
        if let Some((index, _)) = self.locate(task, application) {
            self.recipes[index].successes += 1;
        }
    }
}

fn quoted(task: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = task;
    while let Some(open) = rest.find(['"', '\u{201c}']) {
        let after = &rest[open..];
        let quote = after.chars().next().unwrap_or('"');
        let close_mark = if quote == '"' { '"' } else { '\u{201d}' };
        let body = &after[quote.len_utf8()..];
        let Some(close) = body.find(close_mark) else {
            break;
        };
        found.push(body[..close].to_owned());
        rest = &body[close + close_mark.len_utf8()..];
    }
    found
}

fn mentions(steps: &[RecipeStep], value: &str) -> bool {
    steps.iter().any(|step| {
        matches!(&step.action, StoredAction::SetValue { text } if text.contains(value))
            || step
                .target
                .as_ref()
                .is_some_and(|target| target.name.contains(value))
    })
}

fn slots_of(original: &str, task: &str, steps: &[RecipeStep]) -> Vec<String> {
    let mut candidates = quoted(original);
    for step in steps {
        if let StoredAction::SetValue { text } = &step.action {
            candidates.push(text.clone());
        }
    }
    let mut slots: Vec<String> = Vec::new();
    for candidate in candidates {
        let lowered = candidate.to_lowercase();
        let chars = candidate.chars().count();
        if !(MIN_SLOT_CHARS..=MAX_SLOT_CHARS).contains(&chars)
            || lowered.len() != candidate.len()
            || candidate.trim() != candidate
            || candidate.split_whitespace().count() != candidate.split(' ').count()
            || task.matches(lowered.as_str()).count() != 1
            || !mentions(steps, &candidate)
            || slots.iter().any(|slot| {
                slot.to_lowercase().contains(&lowered) || lowered.contains(&slot.to_lowercase())
            })
        {
            continue;
        }
        slots.push(candidate);
    }
    let literal = slots
        .iter()
        .fold(task.len(), |left, slot| left.saturating_sub(slot.len()));
    if literal < MIN_TEMPLATE_LITERAL_CHARS {
        return Vec::new();
    }
    slots.sort_by_key(|slot| task.find(slot.to_lowercase().as_str()));
    slots
}

fn match_template(template: &str, slots: &[String], task: &str) -> Option<Vec<String>> {
    let collapsed = task.split_whitespace().collect::<Vec<_>>().join(" ");
    let lowered = collapsed.to_lowercase();
    if lowered.len() != collapsed.len() {
        return None;
    }
    let mut literals = Vec::with_capacity(slots.len() + 1);
    let mut cursor = 0;
    for slot in slots {
        let start = cursor + template[cursor..].find(slot.to_lowercase().as_str())?;
        literals.push(&template[cursor..start]);
        cursor = start + slot.len();
    }
    literals.push(&template[cursor..]);
    if literals[1..literals.len() - 1]
        .iter()
        .any(|literal| literal.is_empty())
    {
        return None;
    }
    let mut position = lowered
        .strip_prefix(literals[0])
        .map(|_| literals[0].len())?;
    let mut values = Vec::with_capacity(slots.len());
    for (index, next) in literals[1..].iter().enumerate() {
        let end = if index + 1 == slots.len() {
            if !lowered.ends_with(next) || lowered.len() < position + next.len() {
                return None;
            }
            lowered.len() - next.len()
        } else {
            position + lowered[position..].find(next)?
        };
        let value = &collapsed[position..end];
        let chars = value.chars().count();
        if !(MIN_SLOT_CHARS..=MAX_SLOT_CHARS).contains(&chars) || value.trim() != value {
            return None;
        }
        values.push(value.to_owned());
        position = end + next.len();
    }
    Some(values)
}

fn bind(steps: &[RecipeStep], slots: &[String], values: &[String]) -> Vec<RecipeStep> {
    let substitute = |text: &str| {
        slots
            .iter()
            .zip(values)
            .fold(text.to_owned(), |text, (slot, value)| {
                text.replace(slot.as_str(), value)
            })
    };
    steps
        .iter()
        .map(|step| RecipeStep {
            action: match &step.action {
                StoredAction::SetValue { text } => StoredAction::SetValue {
                    text: substitute(text),
                },
                other => other.clone(),
            },
            target: step.target.as_ref().map(|target| TargetSignature {
                role: target.role.clone(),
                name: substitute(&target.name),
                occurrence: target.occurrence,
            }),
        })
        .collect()
}

pub(crate) fn stored(command: &Command) -> Option<StoredAction> {
    Some(match command {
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
        Command::Show => return None,
    })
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
