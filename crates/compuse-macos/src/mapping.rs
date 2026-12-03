use std::collections::HashMap;
use std::hash::Hash;

use compuse_agent::{Capabilities, Capability, ElementHandle, Key, KeyChord, Role};

pub mod attribute {
    pub const ROLE: &str = "AXRole";
    pub const SUBROLE: &str = "AXSubrole";
    pub const TITLE: &str = "AXTitle";
    pub const DESCRIPTION: &str = "AXDescription";
    pub const VALUE: &str = "AXValue";
    pub const ENABLED: &str = "AXEnabled";
    pub const FOCUSED: &str = "AXFocused";
    pub const SELECTED: &str = "AXSelected";
    pub const EXPANDED: &str = "AXExpanded";
    pub const IDENTIFIER: &str = "AXIdentifier";
    pub const CHILDREN: &str = "AXChildren";
    pub const FOCUSED_WINDOW: &str = "AXFocusedWindow";
    pub const FOCUSED_APPLICATION: &str = "AXFocusedApplication";

    pub const BATCH: [&str; 10] = [
        ROLE,
        SUBROLE,
        TITLE,
        DESCRIPTION,
        ENABLED,
        FOCUSED,
        SELECTED,
        EXPANDED,
        IDENTIFIER,
        CHILDREN,
    ];
}

pub const PRESS_ACTION: &str = "AXPress";
pub const SECURE_TEXT_FIELD_SUBROLE: &str = "AXSecureTextField";

pub mod error {
    pub const SUCCESS: i32 = 0;
    pub const INVALID_UI_ELEMENT: i32 = -25202;
    pub const CANNOT_COMPLETE: i32 = -25204;
    pub const ATTRIBUTE_UNSUPPORTED: i32 = -25205;
    pub const ACTION_UNSUPPORTED: i32 = -25206;
    pub const NOT_IMPLEMENTED: i32 = -25208;
    pub const API_DISABLED: i32 = -25211;
    pub const NO_VALUE: i32 = -25212;
}

pub fn is_password(subrole: Option<&str>) -> bool {
    subrole == Some(SECURE_TEXT_FIELD_SUBROLE)
}

pub fn role_for(role: &str) -> Role {
    match role {
        "AXButton" | "AXMenuButton" | "AXPopUpButton" | "AXDisclosureTriangle" => Role::Button,
        "AXCheckBox" => Role::CheckBox,
        "AXRadioButton" => Role::RadioButton,
        "AXComboBox" => Role::ComboBox,
        "AXTextField" | "AXTextArea" => Role::Edit,
        "AXLink" => Role::Link,
        "AXList" => Role::List,
        "AXMenu" => Role::Menu,
        "AXMenuBar" => Role::MenuBar,
        "AXMenuItem" | "AXMenuBarItem" => Role::MenuItem,
        "AXTabGroup" => Role::Tab,
        "AXOutline" => Role::Tree,
        "AXTable" => Role::Table,
        "AXRow" => Role::Row,
        "AXCell" => Role::Cell,
        "AXSlider" | "AXIncrementor" => Role::Slider,
        "AXScrollBar" => Role::ScrollBar,
        "AXToolbar" => Role::ToolBar,
        "AXStaticText" => Role::Text,
        "AXImage" => Role::Image,
        "AXHeading" => Role::Heading,
        "AXWebArea" => Role::Document,
        "AXWindow" | "AXApplication" => Role::Window,
        "AXGroup" | "AXSplitGroup" | "AXLayoutArea" => Role::Group,
        "AXScrollArea" => Role::Pane,
        _ => Role::Other,
    }
}

pub fn holds_value(role: &str) -> bool {
    matches!(
        role,
        "AXTextField"
            | "AXTextArea"
            | "AXComboBox"
            | "AXCheckBox"
            | "AXRadioButton"
            | "AXSlider"
            | "AXStaticText"
    )
}

pub fn is_editable(role: &str) -> bool {
    matches!(role, "AXTextField" | "AXTextArea" | "AXComboBox")
}

pub fn capabilities(
    role: &str,
    password: bool,
    selectable: bool,
    expandable: bool,
) -> Capabilities {
    let pressable = matches!(
        role,
        "AXButton"
            | "AXMenuButton"
            | "AXPopUpButton"
            | "AXDisclosureTriangle"
            | "AXCheckBox"
            | "AXRadioButton"
            | "AXLink"
            | "AXMenuItem"
            | "AXMenuBarItem"
    );
    let editable = is_editable(role);
    let candidates = [
        (pressable, Capability::Invoke),
        (editable || pressable, Capability::Focus),
        (editable && !password, Capability::SetValue),
        (role == "AXCheckBox", Capability::Toggle),
        (selectable, Capability::Select),
        (
            expandable || role == "AXDisclosureTriangle",
            Capability::ExpandCollapse,
        ),
    ];
    let present: Vec<Capability> = candidates
        .into_iter()
        .filter_map(|(on, capability)| on.then_some(capability))
        .collect();
    Capabilities::of(&present)
}

pub fn checked_from_value(role: &str, number: Option<i64>) -> Option<bool> {
    matches!(role, "AXCheckBox" | "AXRadioButton")
        .then_some(number?)
        .map(|value| value != 0)
}

pub mod key_code {
    pub const RETURN: u16 = 0x24;
    pub const TAB: u16 = 0x30;
    pub const SPACE: u16 = 0x31;
    pub const DELETE: u16 = 0x33;
    pub const ESCAPE: u16 = 0x35;
    pub const COMMAND: u16 = 0x37;
    pub const SHIFT: u16 = 0x38;
    pub const OPTION: u16 = 0x3A;
    pub const CONTROL: u16 = 0x3B;
    pub const HOME: u16 = 0x73;
    pub const PAGE_UP: u16 = 0x74;
    pub const FORWARD_DELETE: u16 = 0x75;
    pub const END: u16 = 0x77;
    pub const PAGE_DOWN: u16 = 0x79;
    pub const LEFT: u16 = 0x7B;
    pub const RIGHT: u16 = 0x7C;
    pub const DOWN: u16 = 0x7D;
    pub const UP: u16 = 0x7E;
}

const LETTERS: [(char, u16); 26] = [
    ('a', 0x00),
    ('s', 0x01),
    ('d', 0x02),
    ('f', 0x03),
    ('h', 0x04),
    ('g', 0x05),
    ('z', 0x06),
    ('x', 0x07),
    ('c', 0x08),
    ('v', 0x09),
    ('b', 0x0B),
    ('q', 0x0C),
    ('w', 0x0D),
    ('e', 0x0E),
    ('r', 0x0F),
    ('y', 0x10),
    ('t', 0x11),
    ('o', 0x1F),
    ('u', 0x20),
    ('i', 0x22),
    ('p', 0x23),
    ('l', 0x25),
    ('j', 0x26),
    ('k', 0x28),
    ('n', 0x2D),
    ('m', 0x2E),
];
const DIGITS: [(char, u16); 10] = [
    ('1', 0x12),
    ('2', 0x13),
    ('3', 0x14),
    ('4', 0x15),
    ('6', 0x16),
    ('5', 0x17),
    ('9', 0x19),
    ('7', 0x1A),
    ('8', 0x1C),
    ('0', 0x1D),
];
const FUNCTION_KEYS: [u16; 12] = [
    0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F,
];

pub fn virtual_key(key: Key) -> Option<u16> {
    use key_code as k;
    let lookup = |table: &[(char, u16)], wanted: char| {
        table
            .iter()
            .find(|(character, _)| *character == wanted)
            .map(|(_, code)| *code)
    };
    match key {
        Key::Letter(letter) => lookup(&LETTERS, letter),
        Key::Digit(digit) => lookup(&DIGITS, digit),
        Key::Function(number) => FUNCTION_KEYS
            .get(usize::from(number).checked_sub(1)?)
            .copied(),
        Key::Enter => Some(k::RETURN),
        Key::Tab => Some(k::TAB),
        Key::Escape => Some(k::ESCAPE),
        Key::Backspace => Some(k::DELETE),
        Key::Delete => Some(k::FORWARD_DELETE),
        Key::Space => Some(k::SPACE),
        Key::Up => Some(k::UP),
        Key::Down => Some(k::DOWN),
        Key::Left => Some(k::LEFT),
        Key::Right => Some(k::RIGHT),
        Key::Home => Some(k::HOME),
        Key::End => Some(k::END),
        Key::PageUp => Some(k::PAGE_UP),
        Key::PageDown => Some(k::PAGE_DOWN),
    }
}

pub mod event_flag {
    pub const SHIFT: u64 = 131_072;
    pub const CONTROL: u64 = 262_144;
    pub const OPTION: u64 = 524_288;
    pub const COMMAND: u64 = 1_048_576;
}

pub fn event_flags(chord: &KeyChord) -> u64 {
    [
        (chord.modifiers.shift, event_flag::SHIFT),
        (chord.modifiers.ctrl, event_flag::CONTROL),
        (chord.modifiers.alt, event_flag::OPTION),
        (chord.modifiers.meta, event_flag::COMMAND),
    ]
    .into_iter()
    .filter_map(|(on, flag)| on.then_some(flag))
    .fold(0, |flags, flag| flags | flag)
}

pub struct HandleRegistry<T> {
    ids: HashMap<T, u64>,
    next: u64,
}

impl<T: Eq + Hash + Clone> Default for HandleRegistry<T> {
    fn default() -> Self {
        Self {
            ids: HashMap::new(),
            next: 1,
        }
    }
}

impl<T: Eq + Hash + Clone> HandleRegistry<T> {
    pub fn assign(&mut self, item: &T) -> ElementHandle {
        let id = match self.ids.get(item) {
            Some(id) => *id,
            None => {
                let id = self.next;
                self.next += 1;
                self.ids.insert(item.clone(), id);
                id
            }
        };
        ElementHandle::new(id.to_le_bytes().to_vec())
    }

    pub fn retain(&mut self, live: &HashMap<u64, T>) {
        self.ids.retain(|_, id| live.contains_key(id));
    }

    pub fn id(handle: &ElementHandle) -> Option<u64> {
        handle.as_bytes().try_into().ok().map(u64::from_le_bytes)
    }
}
