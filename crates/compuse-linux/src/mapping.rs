use compuse_agent::{Capabilities, Capability, ElementHandle, Key, KeyChord, Role};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayServer {
    Wayland,
    X11,
    Unknown,
}

impl DisplayServer {
    pub fn detect() -> Self {
        let session = std::env::var("XDG_SESSION_TYPE")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let wayland = std::env::var("WAYLAND_DISPLAY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        let x11 = std::env::var("DISPLAY")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        if session == "wayland" || (wayland && session != "x11") {
            Self::Wayland
        } else if session == "x11" || x11 {
            Self::X11
        } else {
            Self::Unknown
        }
    }
}

pub fn is_password(role: &str) -> bool {
    let lower = role.trim().to_ascii_lowercase();
    lower == "password-text" || lower == "password_text" || lower == "password text"
}

pub fn role_for(role: &str) -> Role {
    match role
        .trim()
        .to_ascii_lowercase()
        .replace(['_', ' '], "-")
        .as_str()
    {
        "frame" | "window" | "dialog" | "alert" | "application" => Role::Window,
        "panel" | "scroll-pane" | "split-pane" | "viewport" | "filler" => Role::Pane,
        "grouping" | "section" | "layered-pane" | "root-pane" => Role::Group,
        "document-web" | "document-frame" | "document-text" | "document-email" => Role::Document,
        "push-button" | "toggle-button" | "split-button" | "button" => Role::Button,
        "check-box" | "check-menu-item" => Role::CheckBox,
        "radio-button" | "radio-menu-item" => Role::RadioButton,
        "combo-box" => Role::ComboBox,
        "text" | "entry" | "password-text" | "spin-button" | "terminal" => Role::Edit,
        "link" => Role::Link,
        "list" | "list-box" => Role::List,
        "list-item" => Role::ListItem,
        "menu" | "popup-menu" => Role::Menu,
        "menu-bar" => Role::MenuBar,
        "menu-item" => Role::MenuItem,
        "page-tab-list" => Role::Tab,
        "page-tab" => Role::TabItem,
        "tree" | "tree-table" => Role::Tree,
        "tree-item" => Role::TreeItem,
        "table" => Role::Table,
        "table-row" => Role::Row,
        "table-cell" | "table-column-header" | "table-row-header" => Role::Cell,
        "slider" | "dial" => Role::Slider,
        "scroll-bar" => Role::ScrollBar,
        "tool-bar" => Role::ToolBar,
        "label" | "static" | "paragraph" | "status-bar" => Role::Text,
        "image" | "icon" | "canvas" => Role::Image,
        "heading" => Role::Heading,
        _ => Role::Other,
    }
}

pub fn capabilities(
    role: &str,
    password: bool,
    actions: &[String],
    states: &[String],
) -> Capabilities {
    let normalized = role.trim().to_ascii_lowercase().replace(['_', ' '], "-");
    let has_action = |needle: &str| {
        actions
            .iter()
            .any(|action| action.to_ascii_lowercase().contains(needle))
    };
    let has_state = |needle: &str| {
        states
            .iter()
            .any(|state| state.eq_ignore_ascii_case(needle))
    };

    let editable = matches!(
        normalized.as_str(),
        "text" | "entry" | "password-text" | "spin-button" | "combo-box"
    ) || has_state("editable");
    let invokable = matches!(
        normalized.as_str(),
        "push-button"
            | "toggle-button"
            | "split-button"
            | "button"
            | "menu-item"
            | "link"
            | "page-tab"
    ) || has_action("click")
        || has_action("press")
        || has_action("activate");
    let toggleable = matches!(
        normalized.as_str(),
        "check-box" | "toggle-button" | "check-menu-item"
    ) || has_action("toggle");
    let expandable = matches!(normalized.as_str(), "combo-box" | "tree-item" | "menu")
        || has_state("expandable")
        || has_action("expand");
    let selectable = matches!(
        normalized.as_str(),
        "list-item" | "tree-item" | "page-tab" | "radio-button" | "table-row" | "table-cell"
    ) || has_state("selectable");
    let scrollable = matches!(
        normalized.as_str(),
        "scroll-pane" | "document-web" | "document-frame" | "list" | "tree" | "table" | "viewport"
    );

    let mut caps = Vec::new();
    if invokable {
        caps.push(Capability::Invoke);
    }
    if has_state("focusable") || editable || invokable || toggleable || selectable {
        caps.push(Capability::Focus);
    }
    if editable && !password {
        caps.push(Capability::SetValue);
    }
    if toggleable {
        caps.push(Capability::Toggle);
    }
    if expandable {
        caps.push(Capability::ExpandCollapse);
    }
    if selectable {
        caps.push(Capability::Select);
    }
    if scrollable {
        caps.push(Capability::Scroll);
    }
    caps.push(Capability::ScrollIntoView);
    Capabilities::of(&caps)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlePayload {
    pub bus_name: String,
    pub object_path: String,
    pub center_x: i32,
    pub center_y: i32,
    pub is_password: bool,
}

pub fn encode_handle(payload: &HandlePayload) -> ElementHandle {
    let flag = if payload.is_password { "1" } else { "0" };
    let encoded = format!(
        "{}\t{}\t{}\t{}\t{}",
        payload.bus_name, payload.object_path, payload.center_x, payload.center_y, flag
    );
    ElementHandle::new(encoded.into_bytes())
}

pub fn decode_handle(handle: &ElementHandle) -> Option<HandlePayload> {
    let text = std::str::from_utf8(handle.as_bytes()).ok()?;
    let mut parts = text.split('\t');
    let bus_name = parts.next()?.to_owned();
    let object_path = parts.next()?.to_owned();
    let center_x = parts.next()?.parse::<i32>().ok()?;
    let center_y = parts.next()?.parse::<i32>().ok()?;
    let is_password = parts.next()? == "1";
    Some(HandlePayload {
        bus_name,
        object_path,
        center_x,
        center_y,
        is_password,
    })
}

pub fn xdotool_chord(chord: KeyChord) -> String {
    let mut parts = Vec::new();
    if chord.modifiers.ctrl {
        parts.push("ctrl".to_owned());
    }
    if chord.modifiers.alt {
        parts.push("alt".to_owned());
    }
    if chord.modifiers.shift {
        parts.push("shift".to_owned());
    }
    if chord.modifiers.meta {
        parts.push("super".to_owned());
    }
    let key = match chord.key {
        Key::Letter(c) => c.to_string(),
        Key::Digit(c) => c.to_string(),
        Key::Function(n) => format!("F{n}"),
        Key::Enter => "Return".to_owned(),
        Key::Tab => "Tab".to_owned(),
        Key::Escape => "Escape".to_owned(),
        Key::Backspace => "BackSpace".to_owned(),
        Key::Delete => "Delete".to_owned(),
        Key::Space => "space".to_owned(),
        Key::Up => "Up".to_owned(),
        Key::Down => "Down".to_owned(),
        Key::Left => "Left".to_owned(),
        Key::Right => "Right".to_owned(),
        Key::Home => "Home".to_owned(),
        Key::End => "End".to_owned(),
        Key::PageUp => "Prior".to_owned(),
        Key::PageDown => "Next".to_owned(),
    };
    parts.push(key);
    parts.join("+")
}

pub fn evdev_key_code(key: Key) -> Option<u16> {
    match key {
        Key::Letter('a') => Some(30),
        Key::Letter('b') => Some(48),
        Key::Letter('c') => Some(46),
        Key::Letter('d') => Some(32),
        Key::Letter('e') => Some(18),
        Key::Letter('f') => Some(33),
        Key::Letter('g') => Some(34),
        Key::Letter('h') => Some(35),
        Key::Letter('i') => Some(23),
        Key::Letter('j') => Some(36),
        Key::Letter('k') => Some(37),
        Key::Letter('l') => Some(38),
        Key::Letter('m') => Some(50),
        Key::Letter('n') => Some(49),
        Key::Letter('o') => Some(24),
        Key::Letter('p') => Some(25),
        Key::Letter('q') => Some(16),
        Key::Letter('r') => Some(19),
        Key::Letter('s') => Some(31),
        Key::Letter('t') => Some(20),
        Key::Letter('u') => Some(22),
        Key::Letter('v') => Some(47),
        Key::Letter('w') => Some(17),
        Key::Letter('x') => Some(45),
        Key::Letter('y') => Some(21),
        Key::Letter('z') => Some(44),
        Key::Digit('1') => Some(2),
        Key::Digit('2') => Some(3),
        Key::Digit('3') => Some(4),
        Key::Digit('4') => Some(5),
        Key::Digit('5') => Some(6),
        Key::Digit('6') => Some(7),
        Key::Digit('7') => Some(8),
        Key::Digit('8') => Some(9),
        Key::Digit('9') => Some(10),
        Key::Digit('0') => Some(11),
        Key::Function(1) => Some(59),
        Key::Function(2) => Some(60),
        Key::Function(3) => Some(61),
        Key::Function(4) => Some(62),
        Key::Function(5) => Some(63),
        Key::Function(6) => Some(64),
        Key::Function(7) => Some(65),
        Key::Function(8) => Some(66),
        Key::Function(9) => Some(67),
        Key::Function(10) => Some(68),
        Key::Function(11) => Some(87),
        Key::Function(12) => Some(88),
        Key::Enter => Some(28),
        Key::Tab => Some(15),
        Key::Escape => Some(1),
        Key::Backspace => Some(14),
        Key::Delete => Some(111),
        Key::Space => Some(57),
        Key::Up => Some(103),
        Key::Down => Some(108),
        Key::Left => Some(105),
        Key::Right => Some(106),
        Key::Home => Some(102),
        Key::End => Some(107),
        Key::PageUp => Some(104),
        Key::PageDown => Some(109),
        _ => None,
    }
}

pub fn ydotool_key_args(chord: KeyChord) -> Option<Vec<String>> {
    let key_code = evdev_key_code(chord.key)?;
    let mut mods = Vec::new();
    if chord.modifiers.ctrl {
        mods.push(29u16);
    }
    if chord.modifiers.alt {
        mods.push(56u16);
    }
    if chord.modifiers.shift {
        mods.push(42u16);
    }
    if chord.modifiers.meta {
        mods.push(125u16);
    }
    let mut args = Vec::with_capacity((mods.len() + 1) * 2);
    for m in &mods {
        args.push(format!("{m}:1"));
    }
    args.push(format!("{key_code}:1"));
    args.push(format!("{key_code}:0"));
    for m in mods.iter().rev() {
        args.push(format!("{m}:0"));
    }
    Some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_atspi_roles_and_redacts_passwords() {
        assert_eq!(role_for("push-button"), Role::Button);
        assert_eq!(role_for("check_box"), Role::CheckBox);
        assert_eq!(role_for("password-text"), Role::Edit);
        assert_eq!(role_for("document-web"), Role::Document);
        assert!(is_password("password-text"));
        assert!(is_password("password_text"));
        assert!(!is_password("text"));

        let pw_caps = capabilities("password-text", true, &[], &["editable".to_owned()]);
        assert!(!pw_caps.contains(Capability::SetValue));

        let edit_caps = capabilities("entry", false, &[], &["editable".to_owned()]);
        assert!(edit_caps.contains(Capability::SetValue));
        assert!(edit_caps.contains(Capability::Focus));
    }

    #[test]
    fn encodes_and_decodes_element_handles() {
        let payload = HandlePayload {
            bus_name: ":1.42".to_owned(),
            object_path: "/org/a11y/atspi/accessible/12".to_owned(),
            center_x: 320,
            center_y: 180,
            is_password: false,
        };
        let handle = encode_handle(&payload);
        assert_eq!(decode_handle(&handle), Some(payload));
    }

    #[test]
    fn formats_x11_and_wayland_key_chords() {
        let save = KeyChord::parse("ctrl+s").unwrap();
        assert_eq!(xdotool_chord(save), "ctrl+s");
        assert_eq!(
            ydotool_key_args(save),
            Some(vec![
                "29:1".to_owned(),
                "31:1".to_owned(),
                "31:0".to_owned(),
                "29:0".to_owned(),
            ])
        );

        let ret = KeyChord::parse("meta+enter").unwrap();
        assert_eq!(xdotool_chord(ret), "super+Return");
    }
}
