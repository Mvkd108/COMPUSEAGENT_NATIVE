use std::fmt;

use serde::Deserialize;

use crate::element::{Capability, ElementHandle, Role};
use crate::keys::KeyChord;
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
    SwitchApp(String),
    TypeText(String),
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
            Self::ClickPoint { .. } => "click_point",
            Self::Drag { .. } => "drag",
            Self::SwitchApp(_) => "switch_app",
            Self::TypeText(_) => "type_text",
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
            Self::Key(_)
            | Self::Tool { .. }
            | Self::ClickPoint { .. }
            | Self::Drag { .. }
            | Self::SwitchApp(_)
            | Self::TypeText(_) => None,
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
    InvalidText { index: usize },
    InvalidKeys { index: usize },
    InvalidUrl { index: usize },
    DisallowedSite { index: usize },
    UnknownTool { index: usize },
    InvalidToolArgs { index: usize },
    InvalidCoordinates { index: usize },
    DisallowedApp { index: usize },
}

impl PlanRejection {
    pub fn feedback(self) -> String {
        match self {
            Self::TooLarge => "reply exceeded the size limit".to_owned(),
            Self::Malformed => "reply was not one JSON object matching the contract".to_owned(),
            Self::WrongSnapshot => "reply did not name the current snapshot".to_owned(),
            Self::ActionCount => {
                "continue needs 1 to 10 actions; done and give_up need none".to_owned()
            }
            Self::UnknownRef { index } => format!("action {index} names a ref not in the snapshot"),
            Self::MissingRef { index } => format!("action {index} needs a ref"),
            Self::UnexpectedRef { index } => format!("action {index} must not have a ref"),
            Self::Unsupported { index } => format!("action {index} is not offered by its target"),
            Self::Disabled { index } => format!("action {index} targets a disabled element"),
            Self::PasswordTarget { index } => format!("action {index} targets a password field"),
            Self::PaymentCardTarget { index } => {
                format!("action {index} targets a payment-card field")
            }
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
            Self::InvalidCoordinates { index } => {
                format!("action {index} coordinates must be integers from 0 to 1000")
            }
            Self::DisallowedApp { index } => {
                format!("action {index} app is not in the task's allowlist")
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
    x: Option<u16>,
    y: Option<u16>,
    from_x: Option<u16>,
    from_y: Option<u16>,
    to_x: Option<u16>,
    to_y: Option<u16>,
    app: Option<String>,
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
    ClickPoint,
    Drag,
    SwitchApp,
    TypeText,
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
    if action.url.is_some() && action.kind != ReplyKind::Navigate {
        return Err(malformed());
    }
    if (action.name.is_some() || action.args.is_some()) && action.kind != ReplyKind::Tool {
        return Err(malformed());
    }
    if (action.x.is_some() || action.y.is_some()) && action.kind != ReplyKind::ClickPoint {
        return Err(malformed());
    }
    if (action.from_x.is_some()
        || action.from_y.is_some()
        || action.to_x.is_some()
        || action.to_y.is_some())
        && action.kind != ReplyKind::Drag
    {
        return Err(malformed());
    }
    if action.app.is_some() && action.kind != ReplyKind::SwitchApp {
        return Err(malformed());
    }
    let command = match action.kind {
        ReplyKind::ClickPoint => {
            if action.text.is_some() || action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            if action.reference.is_some() {
                return Err(PlanRejection::UnexpectedRef { index });
            }
            let x = action.x.ok_or_else(malformed)?;
            let y = action.y.ok_or_else(malformed)?;
            if x > 1000 || y > 1000 {
                return Err(PlanRejection::InvalidCoordinates { index });
            }
            Command::ClickPoint { x, y }
        }
        ReplyKind::Drag => {
            if action.text.is_some() || action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            if action.reference.is_some() {
                return Err(PlanRejection::UnexpectedRef { index });
            }
            let from_x = action.from_x.ok_or_else(malformed)?;
            let from_y = action.from_y.ok_or_else(malformed)?;
            let to_x = action.to_x.ok_or_else(malformed)?;
            let to_y = action.to_y.ok_or_else(malformed)?;
            if from_x > 1000 || from_y > 1000 || to_x > 1000 || to_y > 1000 {
                return Err(PlanRejection::InvalidCoordinates { index });
            }
            Command::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
            }
        }
        ReplyKind::SwitchApp => {
            if action.text.is_some() || action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            if action.reference.is_some() {
                return Err(PlanRejection::UnexpectedRef { index });
            }
            let app = action.app.ok_or_else(malformed)?;
            if app.trim().is_empty() || !policy.allows_application(&app) {
                return Err(PlanRejection::DisallowedApp { index });
            }
            Command::SwitchApp(app)
        }
        ReplyKind::TypeText => {
            if action.direction.is_some() || action.keys.is_some() {
                return Err(malformed());
            }
            if action.reference.is_some() {
                return Err(PlanRejection::UnexpectedRef { index });
            }
            let text = action.text.ok_or_else(malformed)?;
            if !valid_text(&text, policy.max_text_chars) {
                return Err(PlanRejection::InvalidText { index });
            }
            Command::TypeText(text)
        }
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
    if (raw.is_password || is_credential_field(raw.role, &raw.name)) && command != Command::Focus {
        return Err(PlanRejection::PasswordTarget { index });
    }
    if is_payment_card_field(raw.role, &raw.name) && command != Command::Focus {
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

fn value_input(role: Role) -> bool {
    matches!(
        role,
        Role::Edit | Role::ComboBox | Role::RadioButton | Role::Slider
    )
}

fn label_tokens(label: &str) -> Vec<&str> {
    label
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect()
}

fn phrase(tokens: &[&str], phrase: &[&str]) -> bool {
    tokens.windows(phrase.len()).any(|window| {
        window
            .iter()
            .zip(phrase)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

fn has_word(word: &str, choices: &[&str]) -> bool {
    choices
        .iter()
        .any(|choice| word.eq_ignore_ascii_case(choice))
}

fn non_payment_card_qualifier(word: &str) -> bool {
    has_word(
        word,
        &[
            "membership",
            "member",
            "loyalty",
            "rewards",
            "library",
            "student",
            "insurance",
            "sim",
            "id",
        ],
    )
}

fn has_payment_cue(tokens: &[&str]) -> bool {
    tokens.iter().any(|word| payment_qualifier(word))
}

fn card_number_abbreviation(label: &str, tokens: &[&str]) -> bool {
    let payment = has_payment_cue(tokens);
    let is_payment_card =
        |qualifier: Option<&str>| payment || !qualifier.is_some_and(non_payment_card_qualifier);
    tokens.windows(2).enumerate().any(|(index, pair)| {
        pair[0].eq_ignore_ascii_case("card")
            && has_word(pair[1], &["no", "num"])
            && is_payment_card(index.checked_sub(1).map(|before| tokens[before]))
    }) || label.match_indices('#').any(|(index, _)| {
        let mut before = label[..index]
            .rsplit(|ch: char| !ch.is_alphanumeric())
            .filter(|word| !word.is_empty());
        before
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("card"))
            && is_payment_card(before.next())
    })
}

fn payment_qualifier(word: &str) -> bool {
    has_word(
        word,
        &[
            "credit",
            "debit",
            "billing",
            "payment",
            "gift",
            "visa",
            "mastercard",
            "amex",
        ],
    )
}

fn standalone_month_year(label: &str) -> bool {
    label
        .trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '/')
        .split_once('/')
        .is_some_and(|(month, year)| {
            has_word(month.trim(), &["m", "mm"]) && has_word(year.trim(), &["y", "yy", "yyyy"])
        })
}

fn payment_expiry(label: &str, tokens: &[&str]) -> bool {
    if standalone_month_year(label) {
        return true;
    }
    let expiry_words = ["expiration", "expiry", "exp", "expires"];
    let expiry_phrases = [
        ["valid", "until"],
        ["valid", "through"],
        ["valid", "thru"],
        ["good", "thru"],
        ["good", "through"],
        ["use", "by"],
        ["expires", "on"],
    ];
    let expiry_phrase = |index: usize| {
        tokens
            .get(index..index + 2)
            .is_some_and(|pair| expiry_phrases.iter().any(|cue| phrase(pair, cue)))
    };
    let format_token = |word: &str| has_word(word, &["m", "mm", "dd", "y", "yy", "yyyy"]);
    let explicit_payment = has_payment_cue(tokens);
    let card = tokens.iter().enumerate().any(|(index, word)| {
        word.eq_ignore_ascii_case("card")
            && (explicit_payment
                || !index
                    .checked_sub(1)
                    .is_some_and(|before| non_payment_card_qualifier(tokens[before])))
    });
    let expiry = tokens
        .iter()
        .enumerate()
        .any(|(index, word)| has_word(word, &expiry_words) || expiry_phrase(index));
    if expiry && (explicit_payment || card) {
        return true;
    }
    if expiry {
        return tokens.iter().enumerate().all(|(index, word)| {
            has_word(word, &expiry_words)
                || format_token(word)
                || has_word(word, &["date", "month", "d", "day", "year"])
                || word.bytes().all(|byte| byte.is_ascii_digit())
                || expiry_phrase(index)
                || index.checked_sub(1).is_some_and(expiry_phrase)
        });
    }
    if tokens
        .iter()
        .any(|word| has_word(word, &["d", "dd", "day"]))
    {
        return false;
    }
    let card_cue = card
        || tokens
            .iter()
            .any(|word| payment_qualifier(word) && !has_word(word, &["billing", "payment"]));
    card_cue
        && tokens
            .iter()
            .any(|word| format_token(word) || (card && has_word(word, &["month", "year"])))
}

pub fn is_credential_field(role: Role, label: &str) -> bool {
    if !value_input(role) {
        return false;
    }
    let tokens = label_tokens(label);
    ["password", "passcode", "pin", "credential", "credentials"]
        .iter()
        .any(|word| phrase(&tokens, &[word]))
        || phrase(&tokens, &["one", "time", "code"])
}

pub fn is_payment_card_field(role: Role, label: &str) -> bool {
    let input = value_input(role);
    if !input && !matches!(role, Role::Text | Role::Heading) {
        return false;
    }
    let tokens = label_tokens(label);
    let strict = ["cvv", "cvc", "cvv2", "cvc2"]
        .iter()
        .any(|word| phrase(&tokens, &[word]))
        || [
            ["card", "number"],
            ["credit", "card"],
            ["debit", "card"],
            ["security", "code"],
        ]
        .iter()
        .any(|cue| phrase(&tokens, cue));
    if input {
        strict
            || phrase(&tokens, &["cardholder"])
            || card_number_abbreviation(label, &tokens)
            || payment_expiry(label, &tokens)
    } else {
        strict
            || phrase(&tokens, &["credit"])
            || phrase(&tokens, &["debit"])
            || masked_card_digits(label)
            || valid_card_number(label)
    }
}

fn masked_card_digits(label: &str) -> bool {
    let mut mask = 0;
    for (index, ch) in label.char_indices() {
        if matches!(ch, '•' | '●' | '*' | 'x' | 'X') {
            mask += 1;
        } else if !ch.is_whitespace() {
            if ch.is_ascii_digit()
                && mask >= 2
                && label[index..]
                    .bytes()
                    .take_while(u8::is_ascii_digit)
                    .count()
                    == 4
            {
                return true;
            }
            mask = 0;
        }
    }
    false
}

fn valid_card_number(label: &str) -> bool {
    label
        .split(|ch: char| !ch.is_ascii_digit() && ch != ' ' && ch != '-')
        .any(|run| {
            let digits = || run.bytes().filter(u8::is_ascii_digit);
            (12..=19).contains(&digits().count())
                && digits().any(|digit| digit != b'0')
                && digits()
                    .rev()
                    .enumerate()
                    .map(|(index, digit)| {
                        let digit = u32::from(digit - b'0');
                        if index % 2 == 0 {
                            digit
                        } else {
                            (2 * digit) / 10 + (2 * digit) % 10
                        }
                    })
                    .sum::<u32>()
                    .is_multiple_of(10)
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
