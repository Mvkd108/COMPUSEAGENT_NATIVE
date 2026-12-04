use serde::{Deserialize, Serialize};

use crate::element::RawElement;
use crate::observation::Snapshot;

pub const MAX_GOAL_CONDITIONS: usize = 16;
pub const MAX_GOAL_TEXT: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextMatch {
    Equals(String),
    Contains(String),
}

impl TextMatch {
    fn matches(&self, text: &str) -> bool {
        match self {
            Self::Equals(expected) => text.trim() == expected.trim(),
            Self::Contains(part) => text.to_lowercase().contains(&part.to_lowercase()),
        }
    }

    fn text(&self) -> &str {
        match self {
            Self::Equals(text) | Self::Contains(text) => text,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<TextMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<TextMatch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
}

impl ElementQuery {
    fn matches(&self, element: &RawElement) -> bool {
        if element.is_password {
            return false;
        }
        let state = |wanted: Option<bool>, actual: Option<bool>| {
            wanted.is_none_or(|wanted| actual == Some(wanted))
        };
        self.role
            .as_deref()
            .is_none_or(|role| element.role.as_str() == role)
            && self
                .name
                .as_ref()
                .is_none_or(|name| name.matches(&element.name))
            && self.value.as_ref().is_none_or(|value| {
                element
                    .value
                    .as_deref()
                    .is_some_and(|actual| value.matches(actual))
            })
            && state(self.checked, element.states.checked)
            && state(self.selected, element.states.selected)
            && state(self.expanded, element.states.expanded)
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(role) = &self.role {
            parts.push(role.clone());
        }
        if let Some(name) = &self.name {
            parts.push(format!("named {:?}", name.text()));
        }
        if let Some(value) = &self.value {
            parts.push(format!("with value {:?}", value.text()));
        }
        for (label, wanted) in [
            ("checked", self.checked),
            ("selected", self.selected),
            ("expanded", self.expanded),
        ] {
            if let Some(wanted) = wanted {
                parts.push(format!("{}{label}", if wanted { "" } else { "not " }));
            }
        }
        parts.join(" ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Exists(ElementQuery),
    Absent(ElementQuery),
    All(Vec<Condition>),
    Any(Vec<Condition>),
}

impl Condition {
    fn unmet(&self, snapshot: &Snapshot) -> Vec<String> {
        let found = |query: &ElementQuery| {
            snapshot
                .elements()
                .iter()
                .any(|element| query.matches(&element.raw))
        };
        match self {
            Self::Exists(query) if found(query) => Vec::new(),
            Self::Exists(query) => vec![format!("no {}", query.describe())],
            Self::Absent(query) if found(query) => vec![format!("still a {}", query.describe())],
            Self::Absent(_) => Vec::new(),
            Self::All(conditions) => conditions
                .iter()
                .flat_map(|condition| condition.unmet(snapshot))
                .collect(),
            Self::Any(conditions) => {
                let unmet: Vec<Vec<String>> = conditions
                    .iter()
                    .map(|condition| condition.unmet(snapshot))
                    .collect();
                if unmet.iter().any(Vec::is_empty) {
                    Vec::new()
                } else {
                    vec![format!("none of: {}", unmet.concat().join("; "))]
                }
            }
        }
    }

    fn validate(&self, budget: &mut usize, depth: usize) -> Result<(), GoalError> {
        if depth > 4 {
            return Err(GoalError::TooDeep);
        }
        *budget = budget.checked_sub(1).ok_or(GoalError::TooLarge)?;
        match self {
            Self::Exists(query) | Self::Absent(query) => {
                if query.is_empty() {
                    return Err(GoalError::EmptyQuery);
                }
                let texts = [&query.name, &query.value];
                if query.role.as_deref().is_some_and(|role| role.len() > 32)
                    || texts
                        .iter()
                        .filter_map(|text| text.as_ref())
                        .any(|text| text.text().len() > MAX_GOAL_TEXT)
                {
                    return Err(GoalError::TooLarge);
                }
                Ok(())
            }
            Self::All(conditions) | Self::Any(conditions) => {
                if conditions.is_empty() {
                    return Err(GoalError::EmptyQuery);
                }
                conditions
                    .iter()
                    .try_for_each(|condition| condition.validate(budget, depth + 1))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalError {
    Malformed,
    EmptyQuery,
    TooLarge,
    TooDeep,
}

impl std::fmt::Display for GoalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Malformed => "the goal is not a valid condition",
            Self::EmptyQuery => "a goal condition must name at least one property",
            Self::TooLarge => "the goal has too many conditions or too much text",
            Self::TooDeep => "the goal nests conditions too deeply",
        })
    }
}

impl std::error::Error for GoalError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub condition: Condition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalCheck {
    Met,
    Unmet(Vec<String>),
}

impl Goal {
    pub fn new(condition: Condition) -> Result<Self, GoalError> {
        let mut budget = MAX_GOAL_CONDITIONS;
        condition.validate(&mut budget, 0)?;
        Ok(Self { condition })
    }

    pub fn parse(text: &str) -> Result<Self, GoalError> {
        if text.len() > MAX_GOAL_CONDITIONS * (MAX_GOAL_TEXT + 128) {
            return Err(GoalError::TooLarge);
        }
        let condition: Condition = serde_json::from_str(text).map_err(|_| GoalError::Malformed)?;
        Self::new(condition)
    }

    pub fn check(&self, snapshot: &Snapshot) -> GoalCheck {
        let unmet = self.condition.unmet(snapshot);
        if unmet.is_empty() {
            GoalCheck::Met
        } else {
            GoalCheck::Unmet(unmet)
        }
    }
}
