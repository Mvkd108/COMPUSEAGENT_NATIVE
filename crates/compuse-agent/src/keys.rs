use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Letter(char),
    Digit(char),
    Function(u8),
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Space,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub modifiers: Modifiers,
    pub key: Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChordError;

const MAX_CHORD_LENGTH: usize = 32;

impl KeyChord {
    pub fn parse(text: &str) -> Result<Self, KeyChordError> {
        if text.is_empty() || text.len() > MAX_CHORD_LENGTH {
            return Err(KeyChordError);
        }
        let lowered = text.to_ascii_lowercase();
        let mut parts: Vec<&str> = lowered.split('+').collect();
        let key = parse_key(parts.pop().ok_or(KeyChordError)?)?;
        let mut modifiers = Modifiers::default();
        for part in parts {
            let slot = match part {
                "ctrl" | "control" => &mut modifiers.ctrl,
                "alt" | "option" => &mut modifiers.alt,
                "shift" => &mut modifiers.shift,
                "meta" | "cmd" | "command" | "win" | "super" => &mut modifiers.meta,
                _ => return Err(KeyChordError),
            };
            if *slot {
                return Err(KeyChordError);
            }
            *slot = true;
        }
        Ok(Self { modifiers, key })
    }

    pub fn has_command_modifier(&self) -> bool {
        self.modifiers.ctrl || self.modifiers.alt || self.modifiers.meta
    }
}

fn parse_key(name: &str) -> Result<Key, KeyChordError> {
    let mut characters = name.chars();
    if let (Some(single), None) = (characters.next(), characters.next()) {
        return match single {
            'a'..='z' => Ok(Key::Letter(single)),
            '0'..='9' => Ok(Key::Digit(single)),
            _ => Err(KeyChordError),
        };
    }
    if let Some(number) = name
        .strip_prefix('f')
        .and_then(|digits| digits.parse::<u8>().ok())
    {
        return if (1..=12).contains(&number) && !name.starts_with("f0") {
            Ok(Key::Function(number))
        } else {
            Err(KeyChordError)
        };
    }
    Ok(match name {
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "escape" | "esc" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "space" => Key::Space,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        _ => return Err(KeyChordError),
    })
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Letter(character) | Self::Digit(character) => write!(formatter, "{character}"),
            Self::Function(number) => write!(formatter, "f{number}"),
            Self::Enter => formatter.write_str("enter"),
            Self::Tab => formatter.write_str("tab"),
            Self::Escape => formatter.write_str("escape"),
            Self::Backspace => formatter.write_str("backspace"),
            Self::Delete => formatter.write_str("delete"),
            Self::Space => formatter.write_str("space"),
            Self::Up => formatter.write_str("up"),
            Self::Down => formatter.write_str("down"),
            Self::Left => formatter.write_str("left"),
            Self::Right => formatter.write_str("right"),
            Self::Home => formatter.write_str("home"),
            Self::End => formatter.write_str("end"),
            Self::PageUp => formatter.write_str("pageup"),
            Self::PageDown => formatter.write_str("pagedown"),
        }
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifiers = [
            (self.modifiers.ctrl, "ctrl+"),
            (self.modifiers.alt, "alt+"),
            (self.modifiers.shift, "shift+"),
            (self.modifiers.meta, "meta+"),
        ];
        for (active, prefix) in modifiers {
            if active {
                formatter.write_str(prefix)?;
            }
        }
        write!(formatter, "{}", self.key)
    }
}

impl fmt::Display for KeyChordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a key chord must be optional ctrl/alt/shift/meta modifiers joined by + to one known key")
    }
}

impl std::error::Error for KeyChordError {}
