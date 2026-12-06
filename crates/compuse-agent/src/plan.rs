use std::fmt;

use serde::Deserialize;

use crate::element::{Capability, ElementHandle};
use crate::keys::{Key, KeyChord};
use crate::observation::{ElementRef, Snapshot, SnapshotId};
use crate::policy::{Policy, Risk, derive_risk};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, serde::Serialize)]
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
    Navigate(String),
    Tool { name: String, args: String },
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
            Self::Navigate(_) => "navigate",
            Self::Tool { .. } => "tool",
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
            Self::Key(_) | Self::Tool { .. } => None,
            Self::Navigate(_) => Some(Capability::Navigate),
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
    More,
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
    PaymentCardTarget { index: usize },
    TypingIntoSealedField { index: usize },
    InvalidText { index: usize },
    InvalidKeys { index: usize },
    InvalidUrl { index: usize },
    DisallowedSite { index: usize },
    UnknownTool { index: usize },
    InvalidToolArgs { index: usize },
}

impl PlanRejection {
    pub fn feedback(self) -> String {
        match self {
            Self::TooLarge => "reply exceeded the size limit".to_owned(),
            Self::Malformed => "reply was not one JSON object matching the contract".to_owned(),
            Self::WrongSnapshot => "reply did not name the current snapshot".to_owned(),
            Self::ActionCount => {
                "continue needs 1 to 3 actions; done, give_up and more need none".to_owned()
            }
            Self::UnknownRef { index } => format!("action {index} names a ref not in the snapshot"),
            Self::MissingRef { index } => format!("action {index} needs a ref"),
            Self::UnexpectedRef { index } => format!("action {index} must not have a ref"),
            Self::Unsupported { index } => format!("action {index} is not offered by its target"),
            Self::Disabled { index } => format!("action {index} targets a disabled element"),
            Self::PasswordTarget { index } => format!("action {index} targets a password field"),
            Self::PaymentCardTarget { index } => format!(
                "action {index} would type into a payment card field; ask the user to type card details themselves"
            ),
            Self::TypingIntoSealedField { index } => format!(
                "action {index} would type characters into a focused password or payment card field"
            ),
            Self::InvalidText { index } => {
                format!("action {index} text is empty, too long, or has control characters")
            }
            Self::InvalidKeys { index } => format!("action {index} keys are not a valid chord"),
            Self::InvalidUrl { index } => format!(
                "action {index} url must be https (http only for localhost) without credentials"
            ),
            Self::DisallowedSite { index } => {
                format!("action {index} url is not on an allowed site")
            }
            Self::UnknownTool { index } => format!("action {index} names a tool not offered"),
            Self::InvalidToolArgs { index } => {
                format!("action {index} args must be a JSON object encoded as a string")
            }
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
    More,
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
    url: Option<String>,
    name: Option<String>,
    args: Option<String>,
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
    Navigate,
    Tool,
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
        ReplyStatus::More => PlanStatus::More,
    };
    let count_ok = match status {
        PlanStatus::Continue => (1..=policy.max_actions_per_plan).contains(&reply.actions.len()),
        PlanStatus::Done | PlanStatus::GiveUp | PlanStatus::More => reply.actions.is_empty(),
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
    if action.url.is_some() && action.kind != ReplyKind::Navigate {
        return Err(malformed());
    }
    if (action.name.is_some() || action.args.is_some()) && action.kind != ReplyKind::Tool {
        return Err(malformed());
    }
    let command = match action.kind {
        ReplyKind::Tool => {
            if action.text.is_some() || action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            if action.reference.is_some() {
                return Err(PlanRejection::UnexpectedRef { index });
            }
            let name = action.name.ok_or_else(malformed)?;
            if !policy.allows_tool(&name) {
                return Err(PlanRejection::UnknownTool { index });
            }
            let args = action.args.unwrap_or_else(|| "{}".to_owned());
            if args.len() > policy.max_text_chars {
                return Err(PlanRejection::InvalidToolArgs { index });
            }
            let parsed: serde_json::Value = serde_json::from_str(&args)
                .map_err(|_| PlanRejection::InvalidToolArgs { index })?;
            if !parsed.is_object() {
                return Err(PlanRejection::InvalidToolArgs { index });
            }
            Command::Tool {
                name,
                args: parsed.to_string(),
            }
        }
        ReplyKind::Navigate => {
            if action.text.is_some() || action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            let url = action.url.ok_or_else(malformed)?;
            let site = site_of(&url).ok_or(PlanRejection::InvalidUrl { index })?;
            if !policy.allows_application(&site) {
                return Err(PlanRejection::DisallowedSite { index });
            }
            Command::Navigate(url)
        }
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
    if let Command::Key(chord) = &command
        && !chord.has_command_modifier()
        && matches!(chord.key, Key::Letter(_) | Key::Digit(_))
        && snapshot
            .elements()
            .iter()
            .any(|element| element.raw.states.focused && element.raw.is_sealed())
    {
        return Err(PlanRejection::TypingIntoSealedField { index });
    }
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
    if raw.is_payment_card() && matches!(command, Command::SetValue(_)) {
        return Err(PlanRejection::PaymentCardTarget { index });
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

const MAX_URL_BYTES: usize = 2048;
const LOOPBACK_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

pub fn site_of(raw: &str) -> Option<String> {
    if raw.len() > MAX_URL_BYTES {
        return None;
    }
    let parsed = url::Url::parse(raw).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let secure = parsed.scheme() == "https";
    let loopback = parsed.scheme() == "http" && LOOPBACK_HOSTS.contains(&host.as_str());
    if !(secure || loopback) || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    let site = match parsed.port() {
        Some(port) => format!("web:{host}:{port}"),
        None => format!("web:{host}"),
    };
    Some(site)
}

fn valid_text(text: &str, max_chars: usize) -> bool {
    let count = text.chars().count();
    (1..=max_chars).contains(&count)
        && !text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
}
