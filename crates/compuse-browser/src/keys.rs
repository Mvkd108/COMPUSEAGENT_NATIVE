use compuse_agent::{Key, KeyChord};
use serde_json::{Value, json};

const ALT: i64 = 1;
const CTRL: i64 = 2;
const META: i64 = 4;
const SHIFT: i64 = 8;

struct KeyInfo {
    key: String,
    code: String,
    virtual_key: i64,
    text: Option<String>,
}

fn info(key: Key, shift: bool) -> KeyInfo {
    let named = |key: &str, code: &str, virtual_key: i64, text: Option<&str>| KeyInfo {
        key: key.to_owned(),
        code: code.to_owned(),
        virtual_key,
        text: text.map(str::to_owned),
    };
    match key {
        Key::Letter(letter) => {
            let shown = if shift {
                letter.to_ascii_uppercase()
            } else {
                letter
            };
            KeyInfo {
                key: shown.to_string(),
                code: format!("Key{}", letter.to_ascii_uppercase()),
                virtual_key: i64::from(letter.to_ascii_uppercase() as u8),
                text: Some(shown.to_string()),
            }
        }
        Key::Digit(digit) => KeyInfo {
            key: digit.to_string(),
            code: format!("Digit{digit}"),
            virtual_key: i64::from(digit as u8),
            text: Some(digit.to_string()),
        },
        Key::Function(number) => named(
            &format!("F{number}"),
            &format!("F{number}"),
            0x6F + i64::from(number),
            None,
        ),
        Key::Enter => named("Enter", "Enter", 0x0D, Some("\r")),
        Key::Tab => named("Tab", "Tab", 0x09, None),
        Key::Escape => named("Escape", "Escape", 0x1B, None),
        Key::Backspace => named("Backspace", "Backspace", 0x08, None),
        Key::Delete => named("Delete", "Delete", 0x2E, None),
        Key::Space => named(" ", "Space", 0x20, Some(" ")),
        Key::Up => named("ArrowUp", "ArrowUp", 0x26, None),
        Key::Down => named("ArrowDown", "ArrowDown", 0x28, None),
        Key::Left => named("ArrowLeft", "ArrowLeft", 0x25, None),
        Key::Right => named("ArrowRight", "ArrowRight", 0x27, None),
        Key::Home => named("Home", "Home", 0x24, None),
        Key::End => named("End", "End", 0x23, None),
        Key::PageUp => named("PageUp", "PageUp", 0x21, None),
        Key::PageDown => named("PageDown", "PageDown", 0x22, None),
    }
}

pub fn events(chord: &KeyChord) -> Vec<Value> {
    let held = [
        (chord.modifiers.ctrl, "Control", "ControlLeft", 0x11, CTRL),
        (chord.modifiers.alt, "Alt", "AltLeft", 0x12, ALT),
        (chord.modifiers.shift, "Shift", "ShiftLeft", 0x10, SHIFT),
        (chord.modifiers.meta, "Meta", "MetaLeft", 0x5B, META),
    ];
    let active: Vec<_> = held.iter().filter(|(on, ..)| *on).collect();
    let mut events = Vec::with_capacity(2 + 2 * active.len());
    let mut modifiers = 0;
    for (_, key, code, virtual_key, bit) in &active {
        modifiers |= bit;
        events.push(json!({"type": "rawKeyDown", "key": key, "code": code, "windowsVirtualKeyCode": virtual_key, "modifiers": modifiers}));
    }
    let target = info(chord.key, chord.modifiers.shift);
    let typed = target.text.filter(|_| !chord.has_command_modifier());
    let mut down = json!({"type": if typed.is_some() { "keyDown" } else { "rawKeyDown" }, "key": target.key, "code": target.code, "windowsVirtualKeyCode": target.virtual_key, "modifiers": modifiers});
    if let Some(text) = typed {
        down["text"] = json!(text);
        down["unmodifiedText"] = json!(text);
    }
    events.push(down);
    events.push(json!({"type": "keyUp", "key": target.key, "code": target.code, "windowsVirtualKeyCode": target.virtual_key, "modifiers": modifiers}));
    for (_, key, code, virtual_key, bit) in active.iter().rev() {
        modifiers &= !bit;
        events.push(json!({"type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": virtual_key, "modifiers": modifiers}));
    }
    events
}
