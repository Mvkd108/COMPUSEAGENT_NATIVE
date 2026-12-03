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

    pub fn find(&self, task: &str, application: &str) -> Option<&Recipe> {
        let task = normalize_task(task);
        let application = application.to_lowercase();
        self.recipes
            .iter()
            .find(|recipe| recipe.task == task && recipe.application == application)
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
