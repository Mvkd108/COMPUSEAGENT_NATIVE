use crate::element::RawElement;
use crate::keys::{Key, KeyChord};
use crate::plan::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Risk {
    None,
    External,
    Destructive,
    Financial,
    Credential,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::External => "external",
            Self::Destructive => "destructive",
            Self::Financial => "financial",
            Self::Credential => "credential",
        }
    }

    pub fn requires_confirmation(self) -> bool {
        self != Self::None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    allowed_applications: Vec<String>,
    allowed_tools: Vec<String>,
    pub max_actions_per_plan: usize,
    pub max_text_chars: usize,
    pub max_reply_bytes: usize,
}

impl Policy {
    pub fn new(allowed_applications: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowed_applications: allowed_applications
                .into_iter()
                .map(|application| application.into().to_lowercase())
                .collect(),
            allowed_tools: Vec::new(),
            max_actions_per_plan: 10,
            max_text_chars: 4096,
            max_reply_bytes: 16 * 1024,
        }
    }

    pub fn allow_tools(&mut self, names: impl IntoIterator<Item = String>) {
        self.allowed_tools.extend(names);
    }

    pub fn allows_tool(&self, name: &str) -> bool {
        self.allowed_tools.iter().any(|allowed| allowed == name)
    }

    pub fn allows_application(&self, application: &str) -> bool {
        let application = application.to_lowercase();
        self.allowed_applications.contains(&application)
    }
}

const DESTRUCTIVE: &[&str] = &[
    "delete",
    "remove",
    "discard",
    "erase",
    "uninstall",
    "format",
    "reset",
    "wipe",
    "trash",
    "destroy",
    "clear all",
    "empty trash",
    "overwrite",
    "revoke",
];
const FINANCIAL: &[&str] = &[
    "pay",
    "buy",
    "purchase",
    "checkout",
    "check out",
    "order",
    "transfer",
    "donate",
    "subscribe",
    "place order",
    "pay now",
    "buy now",
    "upgrade",
    "billing",
];
const EXTERNAL: &[&str] = &[
    "send", "share", "publish", "post", "submit", "upload", "reply", "invite", "forward", "tweet",
    "comment", "sync",
];
const CREDENTIAL: &[&str] = &[
    "password",
    "passcode",
    "sign in",
    "signin",
    "log in",
    "login",
    "sign up",
    "signup",
    "authorize",
    "allow access",
    "grant",
    "2fa",
    "otp",
    "verification code",
];

const SAFE_COMMAND_LETTERS: [char; 4] = ['l', 'f', 'a', 'z'];
const CLIPBOARD_LETTERS: [char; 3] = ['c', 'x', 'v'];

pub fn derive_risk(command: &Command, target: Option<&RawElement>) -> Risk {
    match command {
        Command::Key(chord) => key_risk(chord),
        Command::Invoke | Command::Toggle | Command::Select => {
            target.map_or(Risk::None, |element| name_risk(&element.name))
        }
        Command::Focus
        | Command::Expand
        | Command::Collapse
        | Command::ScrollIntoView
        | Command::Scroll(_)
        | Command::SetValue(_)
        | Command::Navigate(_)
        | Command::Tool { .. }
        | Command::ClickPoint { .. }
        | Command::Drag { .. }
        | Command::SwitchApp(_)
        | Command::TypeText(_) => Risk::None,
    }
}

fn key_risk(chord: &KeyChord) -> Risk {
    if !chord.has_command_modifier() {
        return if chord.key == Key::Delete {
            Risk::Destructive
        } else {
            Risk::None
        };
    }
    let only_ctrl_or_meta = !chord.modifiers.alt && (chord.modifiers.ctrl ^ chord.modifiers.meta);
    match chord.key {
        Key::Letter(letter)
            if only_ctrl_or_meta
                && !chord.modifiers.shift
                && SAFE_COMMAND_LETTERS.contains(&letter) =>
        {
            Risk::None
        }
        Key::Letter(letter)
            if only_ctrl_or_meta
                && !chord.modifiers.shift
                && CLIPBOARD_LETTERS.contains(&letter) =>
        {
            Risk::External
        }
        _ => Risk::Destructive,
    }
}

fn name_risk(name: &str) -> Risk {
    let words: Vec<String> = name
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let matches = |keywords: &[&str]| {
        keywords.iter().any(|keyword| {
            let phrase: Vec<&str> = keyword.split(' ').collect();
            words
                .windows(phrase.len())
                .any(|window| window.iter().zip(&phrase).all(|(word, part)| word == part))
        })
    };
    [
        (CREDENTIAL, Risk::Credential),
        (FINANCIAL, Risk::Financial),
        (DESTRUCTIVE, Risk::Destructive),
        (EXTERNAL, Risk::External),
    ]
    .into_iter()
    .find(|(keywords, _)| matches(keywords))
    .map_or(Risk::None, |(_, risk)| risk)
}
