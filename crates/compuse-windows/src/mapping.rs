use compuse_agent::{Capabilities, Capability, ElementHandle, Key, KeyChord, Role};

pub mod control_type {
    pub const BUTTON: i32 = 50000;
    pub const CALENDAR: i32 = 50001;
    pub const CHECK_BOX: i32 = 50002;
    pub const COMBO_BOX: i32 = 50003;
    pub const EDIT: i32 = 50004;
    pub const HYPERLINK: i32 = 50005;
    pub const IMAGE: i32 = 50006;
    pub const LIST_ITEM: i32 = 50007;
    pub const LIST: i32 = 50008;
    pub const MENU: i32 = 50009;
    pub const MENU_BAR: i32 = 50010;
    pub const MENU_ITEM: i32 = 50011;
    pub const PROGRESS_BAR: i32 = 50012;
    pub const RADIO_BUTTON: i32 = 50013;
    pub const SCROLL_BAR: i32 = 50014;
    pub const SLIDER: i32 = 50015;
    pub const SPINNER: i32 = 50016;
    pub const STATUS_BAR: i32 = 50017;
    pub const TAB: i32 = 50018;
    pub const TAB_ITEM: i32 = 50019;
    pub const TEXT: i32 = 50020;
    pub const TOOL_BAR: i32 = 50021;
    pub const TOOL_TIP: i32 = 50022;
    pub const TREE: i32 = 50023;
    pub const TREE_ITEM: i32 = 50024;
    pub const CUSTOM: i32 = 50025;
    pub const GROUP: i32 = 50026;
    pub const THUMB: i32 = 50027;
    pub const DATA_GRID: i32 = 50028;
    pub const DATA_ITEM: i32 = 50029;
    pub const DOCUMENT: i32 = 50030;
    pub const SPLIT_BUTTON: i32 = 50031;
    pub const WINDOW: i32 = 50032;
    pub const PANE: i32 = 50033;
    pub const HEADER: i32 = 50034;
    pub const HEADER_ITEM: i32 = 50035;
    pub const TABLE: i32 = 50036;
    pub const TITLE_BAR: i32 = 50037;
    pub const SEPARATOR: i32 = 50038;
    pub const SEMANTIC_ZOOM: i32 = 50039;
    pub const APP_BAR: i32 = 50040;
}

pub mod property {
    pub const RUNTIME_ID: i32 = 30000;
    pub const BOUNDING_RECTANGLE: i32 = 30001;
    pub const CONTROL_TYPE: i32 = 30003;
    pub const NAME: i32 = 30005;
    pub const HAS_KEYBOARD_FOCUS: i32 = 30008;
    pub const IS_KEYBOARD_FOCUSABLE: i32 = 30009;
    pub const IS_ENABLED: i32 = 30010;
    pub const AUTOMATION_ID: i32 = 30011;
    pub const IS_PASSWORD: i32 = 30019;
    pub const IS_OFFSCREEN: i32 = 30022;
    pub const IS_EXPAND_COLLAPSE_PATTERN_AVAILABLE: i32 = 30028;
    pub const IS_INVOKE_PATTERN_AVAILABLE: i32 = 30031;
    pub const IS_SCROLL_PATTERN_AVAILABLE: i32 = 30034;
    pub const IS_SCROLL_ITEM_PATTERN_AVAILABLE: i32 = 30035;
    pub const IS_SELECTION_ITEM_PATTERN_AVAILABLE: i32 = 30036;
    pub const IS_TOGGLE_PATTERN_AVAILABLE: i32 = 30041;
    pub const IS_VALUE_PATTERN_AVAILABLE: i32 = 30043;
    pub const VALUE_VALUE: i32 = 30045;
    pub const VALUE_IS_READ_ONLY: i32 = 30046;
    pub const EXPAND_COLLAPSE_STATE: i32 = 30070;
    pub const SELECTION_ITEM_IS_SELECTED: i32 = 30079;
    pub const TOGGLE_STATE: i32 = 30086;

    pub const CACHED: [i32; 21] = [
        RUNTIME_ID,
        BOUNDING_RECTANGLE,
        CONTROL_TYPE,
        NAME,
        HAS_KEYBOARD_FOCUS,
        IS_KEYBOARD_FOCUSABLE,
        IS_ENABLED,
        AUTOMATION_ID,
        IS_PASSWORD,
        IS_OFFSCREEN,
        IS_EXPAND_COLLAPSE_PATTERN_AVAILABLE,
        IS_INVOKE_PATTERN_AVAILABLE,
        IS_SCROLL_PATTERN_AVAILABLE,
        IS_SCROLL_ITEM_PATTERN_AVAILABLE,
        IS_SELECTION_ITEM_PATTERN_AVAILABLE,
        IS_TOGGLE_PATTERN_AVAILABLE,
        IS_VALUE_PATTERN_AVAILABLE,
        VALUE_IS_READ_ONLY,
        EXPAND_COLLAPSE_STATE,
        SELECTION_ITEM_IS_SELECTED,
        TOGGLE_STATE,
    ];
}

pub mod pattern {
    pub const INVOKE: i32 = 10000;
    pub const VALUE: i32 = 10002;
    pub const SCROLL: i32 = 10004;
    pub const EXPAND_COLLAPSE: i32 = 10005;
    pub const SELECTION_ITEM: i32 = 10010;
    pub const TOGGLE: i32 = 10015;
    pub const SCROLL_ITEM: i32 = 10017;
}

pub mod virtual_key {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const RETURN: u16 = 0x0D;
    pub const SHIFT: u16 = 0x10;
    pub const CONTROL: u16 = 0x11;
    pub const MENU: u16 = 0x12;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PRIOR: u16 = 0x21;
    pub const NEXT: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const DELETE: u16 = 0x2E;
    pub const DIGIT_0: u16 = 0x30;
    pub const LETTER_A: u16 = 0x41;
    pub const LWIN: u16 = 0x5B;
    pub const F1: u16 = 0x70;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraversalLimits {
    pub max_nodes: usize,
    pub max_depth: u16,
}

impl Default for TraversalLimits {
    fn default() -> Self {
        Self {
            max_nodes: 5000,
            max_depth: 64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PatternAvailability {
    pub invoke: bool,
    pub value: bool,
    pub value_read_only: bool,
    pub toggle: bool,
    pub expand_collapse: bool,
    pub expand_collapse_is_leaf: bool,
    pub selection_item: bool,
    pub scroll: bool,
    pub scroll_item: bool,
    pub keyboard_focusable: bool,
}

pub fn role_for_control_type(id: i32) -> Role {
    use self::control_type as ct;
    match id {
        ct::BUTTON | ct::SPLIT_BUTTON => Role::Button,
        ct::CHECK_BOX => Role::CheckBox,
        ct::RADIO_BUTTON => Role::RadioButton,
        ct::COMBO_BOX => Role::ComboBox,
        ct::EDIT => Role::Edit,
        ct::HYPERLINK => Role::Link,
        ct::IMAGE => Role::Image,
        ct::LIST => Role::List,
        ct::LIST_ITEM => Role::ListItem,
        ct::MENU => Role::Menu,
        ct::MENU_BAR => Role::MenuBar,
        ct::MENU_ITEM => Role::MenuItem,
        ct::TAB => Role::Tab,
        ct::TAB_ITEM => Role::TabItem,
        ct::TREE => Role::Tree,
        ct::TREE_ITEM => Role::TreeItem,
        ct::TABLE | ct::DATA_GRID => Role::Table,
        ct::DATA_ITEM => Role::Row,
        ct::HEADER_ITEM => Role::Cell,
        ct::SLIDER | ct::SPINNER => Role::Slider,
        ct::SCROLL_BAR => Role::ScrollBar,
        ct::TOOL_BAR | ct::APP_BAR => Role::ToolBar,
        ct::TEXT | ct::TOOL_TIP => Role::Text,
        ct::DOCUMENT => Role::Document,
        ct::WINDOW => Role::Window,
        ct::PANE => Role::Pane,
        ct::GROUP | ct::HEADER | ct::STATUS_BAR | ct::CALENDAR => Role::Group,
        _ => Role::Other,
    }
}

pub fn capabilities(patterns: PatternAvailability) -> Capabilities {
    let candidates = [
        (patterns.invoke, Capability::Invoke),
        (patterns.keyboard_focusable, Capability::Focus),
        (
            patterns.value && !patterns.value_read_only,
            Capability::SetValue,
        ),
        (patterns.toggle, Capability::Toggle),
        (
            patterns.expand_collapse && !patterns.expand_collapse_is_leaf,
            Capability::ExpandCollapse,
        ),
        (patterns.selection_item, Capability::Select),
        (patterns.scroll, Capability::Scroll),
        (patterns.scroll_item, Capability::ScrollIntoView),
    ];
    let present: Vec<Capability> = candidates
        .into_iter()
        .filter_map(|(available, capability)| available.then_some(capability))
        .collect();
    Capabilities::of(&present)
}

pub fn toggle_state(state: i32) -> Option<bool> {
    match state {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub const EXPAND_COLLAPSE_LEAF: i32 = 3;

pub fn expand_state(state: i32) -> Option<bool> {
    match state {
        0 => Some(false),
        1 | 2 => Some(true),
        _ => None,
    }
}

pub fn handle_from_runtime_id(runtime_id: &[i32]) -> Option<ElementHandle> {
    (!runtime_id.is_empty()).then(|| {
        ElementHandle::new(
            runtime_id
                .iter()
                .flat_map(|part| part.to_le_bytes())
                .collect::<Vec<u8>>(),
        )
    })
}

pub fn image_file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyStroke {
    pub virtual_key: u16,
    pub key_up: bool,
    pub extended: bool,
}

fn virtual_key_for(key: Key) -> (u16, bool) {
    use virtual_key as vk;
    let letter_or_digit =
        |base: u16, character: char, origin: char| base + (character as u16 - origin as u16);
    match key {
        Key::Letter(character) => (letter_or_digit(vk::LETTER_A, character, 'a'), false),
        Key::Digit(character) => (letter_or_digit(vk::DIGIT_0, character, '0'), false),
        Key::Function(number) => (vk::F1 + u16::from(number) - 1, false),
        Key::Enter => (vk::RETURN, false),
        Key::Tab => (vk::TAB, false),
        Key::Escape => (vk::ESCAPE, false),
        Key::Backspace => (vk::BACK, false),
        Key::Space => (vk::SPACE, false),
        Key::Delete => (vk::DELETE, true),
        Key::Up => (vk::UP, true),
        Key::Down => (vk::DOWN, true),
        Key::Left => (vk::LEFT, true),
        Key::Right => (vk::RIGHT, true),
        Key::Home => (vk::HOME, true),
        Key::End => (vk::END, true),
        Key::PageUp => (vk::PRIOR, true),
        Key::PageDown => (vk::NEXT, true),
    }
}

pub fn key_strokes(chord: &KeyChord) -> Vec<KeyStroke> {
    let modifiers = [
        (chord.modifiers.ctrl, virtual_key::CONTROL, false),
        (chord.modifiers.alt, virtual_key::MENU, false),
        (chord.modifiers.shift, virtual_key::SHIFT, false),
        (chord.modifiers.meta, virtual_key::LWIN, true),
    ];
    let held: Vec<(u16, bool)> = modifiers
        .into_iter()
        .filter_map(|(active, code, extended)| active.then_some((code, extended)))
        .collect();
    let (code, extended) = virtual_key_for(chord.key);
    let press = |(virtual_key, extended): (u16, bool), key_up: bool| KeyStroke {
        virtual_key,
        key_up,
        extended,
    };
    held.iter()
        .map(|modifier| press(*modifier, false))
        .chain([
            press((code, extended), false),
            press((code, extended), true),
        ])
        .chain(held.iter().rev().map(|modifier| press(*modifier, true)))
        .collect()
}
