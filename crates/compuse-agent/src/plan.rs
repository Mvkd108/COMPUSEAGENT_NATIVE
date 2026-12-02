use std::fmt;

use serde::Deserialize;

use crate::element::{Capability, ElementHandle};
use crate::keys::KeyChord;
use crate::observation::{ElementRef, Snapshot, SnapshotId};
use crate::policy::{Policy, Risk, derive_risk};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Invoke,
    Focus,
    Toggle,
    Expand,
    Collapse,
    Select,
    ScrollIntoView,
    Scroll(Direction),
    SetValue(String),
    Key(KeyChord),
}

impl Command {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Invoke => "invoke",
            Self::Focus => "focus",
            Self::Toggle => "toggle",
            Self::Expand => "expand",
            Self::Collapse => "collapse",
            Self::Select => "select",
            Self::ScrollIntoView => "scroll_into_view",
            Self::Scroll(_) => "scroll",
            Self::SetValue(_) => "set_value",
            Self::Key(_) => "key",
        }
    }

    fn required_capability(&self) -> Option<Capability> {
        match self {
            Self::Invoke => Some(Capability::Invoke),
            Self::Focus => Some(Capability::Focus),
            Self::Toggle => Some(Capability::Toggle),
            Self::Expand | Self::Collapse => Some(Capability::ExpandCollapse),
            Self::Select => Some(Capability::Select),
            Self::ScrollIntoView => Some(Capability::ScrollIntoView),
            Self::Scroll(_) => Some(Capability::Scroll),
            Self::SetValue(_) => Some(Capability::SetValue),
            Self::Key(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedAction {
    pub command: Command,
    pub target: Option<(ElementRef, ElementHandle)>,
    pub risk: Risk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanStatus {
    Continue,
    Done,
    GiveUp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedPlan {
    pub status: PlanStatus,
    pub actions: Vec<ValidatedAction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanRejection {
    TooLarge,
    Malformed,
    WrongSnapshot,
    ActionCount,
    UnknownRef { index: usize },
    MissingRef { index: usize },
    UnexpectedRef { index: usize },
    Unsupported { index: usize },
    Disabled { index: usize },
    PasswordTarget { index: usize },
    InvalidText { index: usize },
    InvalidKeys { index: usize },
}

impl PlanRejection {
    pub fn feedback(self) -> String {
        match self {
            Self::TooLarge => "reply exceeded the size limit".to_owned(),
            Self::Malformed => "reply was not one JSON object matching the contract".to_owned(),
            Self::WrongSnapshot => "reply did not name the current snapshot".to_owned(),
            Self::ActionCount => {
                "continue needs 1 to 3 actions; done and give_up need none".to_owned()
            }
            Self::UnknownRef { index } => format!("action {index} names a ref not in the snapshot"),
            Self::MissingRef { index } => format!("action {index} needs a ref"),
            Self::UnexpectedRef { index } => format!("action {index} must not have a ref"),
            Self::Unsupported { index } => format!("action {index} is not offered by its target"),
            Self::Disabled { index } => format!("action {index} targets a disabled element"),
            Self::PasswordTarget { index } => format!("action {index} targets a password field"),
            Self::InvalidText { index } => {
                format!("action {index} text is empty, too long, or has control characters")
            }
            Self::InvalidKeys { index } => format!("action {index} keys are not a valid chord"),
        }
    }
}

impl fmt::Display for PlanRejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.feedback())
    }
}

impl std::error::Error for PlanRejection {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    snapshot: String,
    status: ReplyStatus,
    actions: Vec<ReplyAction>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ReplyStatus {
    Continue,
    Done,
    GiveUp,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplyAction {
    #[serde(rename = "do")]
    kind: ReplyKind,
    #[serde(rename = "ref")]
    reference: Option<String>,
    text: Option<String>,
    direction: Option<Direction>,
    keys: Option<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ReplyKind {
    Invoke,
    Focus,
    Toggle,
    Expand,
    Collapse,
    Select,
    ScrollIntoView,
    Scroll,
    SetValue,
    Key,
}

pub fn parse_plan(
    raw: &str,
    snapshot: &Snapshot,
    policy: &Policy,
) -> Result<ValidatedPlan, PlanRejection> {
    if raw.len() > policy.max_reply_bytes {
        return Err(PlanRejection::TooLarge);
    }
    let reply: Reply = serde_json::from_str(raw.trim()).map_err(|_| PlanRejection::Malformed)?;
    if SnapshotId::parse(&reply.snapshot) != Some(snapshot.id()) {
        return Err(PlanRejection::WrongSnapshot);
    }
    let status = match reply.status {
        ReplyStatus::Continue => PlanStatus::Continue,
        ReplyStatus::Done => PlanStatus::Done,
        ReplyStatus::GiveUp => PlanStatus::GiveUp,
    };
    let count_ok = match status {
        PlanStatus::Continue => (1..=policy.max_actions_per_plan).contains(&reply.actions.len()),
        PlanStatus::Done | PlanStatus::GiveUp => reply.actions.is_empty(),
    };
    if !count_ok {
        return Err(PlanRejection::ActionCount);
    }
    let actions = reply
        .actions
        .into_iter()
        .enumerate()
        .map(|(index, action)| validate_action(index, action, snapshot, policy))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ValidatedPlan { status, actions })
}

fn validate_action(
    index: usize,
    action: ReplyAction,
    snapshot: &Snapshot,
    policy: &Policy,
) -> Result<ValidatedAction, PlanRejection> {
    let malformed = || PlanRejection::Malformed;
    let command = match action.kind {
        ReplyKind::SetValue => {
            if action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            let text = action.text.ok_or_else(malformed)?;
            if !valid_text(&text, policy.max_text_chars) {
                return Err(PlanRejection::InvalidText { index });
            }
            Command::SetValue(text)
        }
        ReplyKind::Scroll => {
            if action.text.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            Command::Scroll(action.direction.ok_or_else(malformed)?)
        }
        ReplyKind::Key => {
            if action.text.is_some() || action.direction.is_some() {
                return Err(malformed());
            }
            if action.reference.is_some() {
                return Err(PlanRejection::UnexpectedRef { index });
            }
            let keys = action.keys.ok_or_else(malformed)?;
            Command::Key(KeyChord::parse(&keys).map_err(|_| PlanRejection::InvalidKeys { index })?)
        }
        simple => {
            if action.text.is_some() || action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            match simple {
                ReplyKind::Invoke => Command::Invoke,
                ReplyKind::Focus => Command::Focus,
                ReplyKind::Toggle => Command::Toggle,
                ReplyKind::Expand => Command::Expand,
                ReplyKind::Collapse => Command::Collapse,
                ReplyKind::Select => Command::Select,
                _ => Command::ScrollIntoView,
            }
        }
    };
    let Some(capability) = command.required_capability() else {
        let risk = derive_risk(&command, None);
        return Ok(ValidatedAction {
            command,
            target: None,
            risk,
        });
    };
    let reference = action
        .reference
        .ok_or(PlanRejection::MissingRef { index })?;
    let element = ElementRef::parse(&reference)
        .and_then(|reference| snapshot.element(reference))
        .ok_or(PlanRejection::UnknownRef { index })?;
    let raw = &element.raw;
    if raw.is_password && command != Command::Focus {
        return Err(PlanRejection::PasswordTarget { index });
    }
    if !raw.capabilities.contains(capability) {
        return Err(PlanRejection::Unsupported { index });
    }
    if !raw.states.enabled {
        return Err(PlanRejection::Disabled { index });
    }
    let risk = derive_risk(&command, Some(raw));
    Ok(ValidatedAction {
        command,
        target: Some((element.reference, raw.handle.clone())),
        risk,
    })
}

fn valid_text(text: &str, max_chars: usize) -> bool {
    let count = text.chars().count();
    (1..=max_chars).contains(&count)
        && !text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
}
