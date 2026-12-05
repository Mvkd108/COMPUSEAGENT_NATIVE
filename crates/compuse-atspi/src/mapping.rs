use compuse_agent::{Capabilities, Capability, Command, ElementHandle, ElementStates, Role};

pub mod interface {
    pub const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
    pub const ACTION: &str = "org.a11y.atspi.Action";
    pub const COMPONENT: &str = "org.a11y.atspi.Component";
    pub const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
    pub const SELECTION: &str = "org.a11y.atspi.Selection";
    pub const TEXT: &str = "org.a11y.atspi.Text";
    pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
}

pub mod role {
    pub const CHECK_BOX: u32 = 7;
    pub const CHECK_MENU_ITEM: u32 = 8;
    pub const COMBO_BOX: u32 = 11;
    pub const DIALOG: u32 = 16;
    pub const FRAME: u32 = 23;
    pub const IMAGE: u32 = 27;
    pub const LABEL: u32 = 29;
    pub const LIST: u32 = 31;
    pub const LIST_ITEM: u32 = 32;
    pub const MENU: u32 = 33;
    pub const MENU_BAR: u32 = 34;
    pub const MENU_ITEM: u32 = 35;
    pub const PAGE_TAB: u32 = 37;
    pub const PAGE_TAB_LIST: u32 = 38;
    pub const PANEL: u32 = 39;
    pub const PASSWORD_TEXT: u32 = 40;
    pub const POPUP_MENU: u32 = 41;
    pub const PUSH_BUTTON: u32 = 43;
    pub const RADIO_BUTTON: u32 = 44;
    pub const RADIO_MENU_ITEM: u32 = 45;
    pub const SCROLL_BAR: u32 = 48;
    pub const SCROLL_PANE: u32 = 49;
    pub const SLIDER: u32 = 51;
    pub const SPIN_BUTTON: u32 = 52;
    pub const TABLE: u32 = 55;
    pub const TABLE_CELL: u32 = 56;
    pub const TEXT: u32 = 61;
    pub const TOGGLE_BUTTON: u32 = 62;
    pub const TOOL_BAR: u32 = 63;
    pub const TREE: u32 = 65;
    pub const TREE_TABLE: u32 = 66;
    pub const WINDOW: u32 = 69;
    pub const APPLICATION: u32 = 75;
    pub const ENTRY: u32 = 79;
    pub const DOCUMENT_FRAME: u32 = 82;
    pub const HEADING: u32 = 83;
    pub const SECTION: u32 = 85;
    pub const FORM: u32 = 87;
    pub const LINK: u32 = 88;
    pub const TABLE_ROW: u32 = 90;
    pub const TREE_ITEM: u32 = 91;
    pub const DOCUMENT_SPREADSHEET: u32 = 92;
    pub const DOCUMENT_PRESENTATION: u32 = 93;
    pub const DOCUMENT_TEXT: u32 = 94;
    pub const DOCUMENT_WEB: u32 = 95;
    pub const DOCUMENT_EMAIL: u32 = 96;
    pub const LIST_BOX: u32 = 98;
    pub const GROUPING: u32 = 99;
    pub const STATIC: u32 = 116;
    pub const PUSH_BUTTON_MENU: u32 = 129;
}

pub mod state {
    pub const ACTIVE: u32 = 1;
    pub const CHECKED: u32 = 4;
    pub const EDITABLE: u32 = 7;
    pub const ENABLED: u32 = 8;
    pub const EXPANDABLE: u32 = 9;
    pub const EXPANDED: u32 = 10;
    pub const FOCUSABLE: u32 = 11;
    pub const FOCUSED: u32 = 12;
    pub const SELECTABLE: u32 = 22;
    pub const SELECTED: u32 = 23;
    pub const SENSITIVE: u32 = 24;
    pub const SHOWING: u32 = 25;
    pub const VISIBLE: u32 = 30;
    pub const CHECKABLE: u32 = 41;
    pub const READ_ONLY: u32 = 43;
}

pub const COORD_SCREEN: u32 = 0;
pub const SCROLL_ANYWHERE: u32 = 6;

pub fn has_state(words: &[u32], bit: u32) -> bool {
    let word = usize::try_from(bit / 32).unwrap_or(usize::MAX);
    words
        .get(word)
        .is_some_and(|value| value & (1 << (bit % 32)) != 0)
}

pub fn role_for(code: u32) -> Role {
    match code {
        role::PUSH_BUTTON | role::PUSH_BUTTON_MENU | role::TOGGLE_BUTTON => Role::Button,
        role::CHECK_BOX | role::CHECK_MENU_ITEM => Role::CheckBox,
        role::RADIO_BUTTON | role::RADIO_MENU_ITEM => Role::RadioButton,
        role::COMBO_BOX => Role::ComboBox,
        role::TEXT | role::ENTRY | role::PASSWORD_TEXT | role::SPIN_BUTTON => Role::Edit,
        role::LINK => Role::Link,
        role::LIST | role::LIST_BOX => Role::List,
        role::LIST_ITEM => Role::ListItem,
        role::MENU | role::POPUP_MENU => Role::Menu,
        role::MENU_BAR => Role::MenuBar,
        role::MENU_ITEM => Role::MenuItem,
        role::PAGE_TAB_LIST => Role::Tab,
        role::PAGE_TAB => Role::TabItem,
        role::TREE | role::TREE_TABLE => Role::Tree,
        role::TREE_ITEM => Role::TreeItem,
        role::TABLE => Role::Table,
        role::TABLE_ROW => Role::Row,
        role::TABLE_CELL => Role::Cell,
        role::SLIDER => Role::Slider,
        role::SCROLL_BAR => Role::ScrollBar,
        role::TOOL_BAR => Role::ToolBar,
        role::LABEL | role::STATIC => Role::Text,
        role::IMAGE => Role::Image,
        role::HEADING => Role::Heading,
        role::DOCUMENT_FRAME
        | role::DOCUMENT_SPREADSHEET
        | role::DOCUMENT_PRESENTATION
        | role::DOCUMENT_TEXT
        | role::DOCUMENT_WEB
        | role::DOCUMENT_EMAIL => Role::Document,
        role::WINDOW | role::FRAME | role::DIALOG | role::APPLICATION => Role::Window,
        role::PANEL | role::SECTION | role::FORM | role::GROUPING => Role::Group,
        role::SCROLL_PANE => Role::Pane,
        _ => Role::Other,
    }
}

pub fn is_password(code: u32) -> bool {
    code == role::PASSWORD_TEXT
}

fn checkable(code: u32, states: &[u32]) -> bool {
    has_state(states, state::CHECKABLE)
        || matches!(
            code,
            role::CHECK_BOX
                | role::CHECK_MENU_ITEM
                | role::RADIO_BUTTON
                | role::RADIO_MENU_ITEM
                | role::TOGGLE_BUTTON
        )
}

pub fn element_states(code: u32, states: &[u32]) -> ElementStates {
    let optional = |applies: bool, bit: u32| applies.then(|| has_state(states, bit));
    ElementStates {
        enabled: code == role::APPLICATION
            || has_state(states, state::ENABLED)
            || has_state(states, state::SENSITIVE),
        focused: has_state(states, state::FOCUSED),
        checked: optional(checkable(code, states), state::CHECKED),
        expanded: optional(has_state(states, state::EXPANDABLE), state::EXPANDED),
        selected: optional(has_state(states, state::SELECTABLE), state::SELECTED),
    }
}

const INVOKE_ACTIONS: [&str; 5] = ["click", "press", "activate", "jump", "open"];
const TOGGLE_ACTIONS: [&str; 3] = ["toggle", "click", "activate"];
const EXPAND_ACTIONS: [&str; 3] = ["expand or contract", "expand or collapse", "toggle"];

fn find_action(actions: &[String], wanted: &[&str]) -> Option<i32> {
    wanted.iter().find_map(|name| {
        actions
            .iter()
            .position(|action| action.eq_ignore_ascii_case(name))
            .and_then(|index| i32::try_from(index).ok())
    })
}

pub fn action_for(command: &Command, actions: &[String]) -> Option<i32> {
    match command {
        Command::Invoke => {
            find_action(actions, &INVOKE_ACTIONS).or_else(|| (!actions.is_empty()).then_some(0))
        }
        Command::Toggle => find_action(actions, &TOGGLE_ACTIONS),
        Command::Expand | Command::Collapse => find_action(actions, &EXPAND_ACTIONS),
        _ => None,
    }
}

pub struct NodeFacts<'a> {
    pub role: u32,
    pub states: &'a [u32],
    pub interfaces: &'a [String],
    pub actions: &'a [String],
}

pub fn capabilities(facts: &NodeFacts<'_>) -> Capabilities {
    let has_interface = |name: &str| facts.interfaces.iter().any(|item| item == name);
    let states = facts.states;
    let mut out = Vec::new();
    let editable_text = has_interface(interface::EDITABLE_TEXT)
        && has_state(states, state::EDITABLE)
        && !has_state(states, state::READ_ONLY);
    if !facts.actions.is_empty() && !editable_text {
        if checkable(facts.role, states) {
            if action_for(&Command::Toggle, facts.actions).is_some() {
                out.push(Capability::Toggle);
            }
        } else if action_for(&Command::Invoke, facts.actions).is_some() {
            out.push(Capability::Invoke);
        }
    }
    if has_state(states, state::EXPANDABLE) && action_for(&Command::Expand, facts.actions).is_some()
    {
        out.push(Capability::ExpandCollapse);
    }
    if editable_text {
        out.push(Capability::SetValue);
    }
    if has_interface(interface::COMPONENT) {
        if has_state(states, state::FOCUSABLE) {
            out.push(Capability::Focus);
        }
        out.push(Capability::ScrollIntoView);
    }
    if has_state(states, state::SELECTABLE) {
        out.push(Capability::Select);
    }
    if !out
        .iter()
        .any(|capability| *capability != Capability::ScrollIntoView)
    {
        return Capabilities::of(&[]);
    }
    Capabilities::of(&out)
}

pub fn encode_handle(bus: &str, path: &str) -> ElementHandle {
    let mut bytes = Vec::with_capacity(bus.len() + path.len() + 1);
    bytes.extend_from_slice(bus.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(path.as_bytes());
    ElementHandle::new(bytes)
}

pub fn decode_handle(handle: &ElementHandle) -> Option<(&str, &str)> {
    let bytes = handle.as_bytes();
    let split = bytes.iter().position(|byte| *byte == 0)?;
    let bus = std::str::from_utf8(&bytes[..split]).ok()?;
    let path = std::str::from_utf8(&bytes[split + 1..]).ok()?;
    (!bus.is_empty() && path.starts_with('/')).then_some((bus, path))
}

pub fn application_matches(wanted: &str, name: &str) -> bool {
    let wanted = wanted.trim().to_lowercase();
    let name = name.to_lowercase();
    !wanted.is_empty()
        && (name == wanted
            || name.trim_end_matches(".exe") == wanted.trim_end_matches(".exe")
            || name.split('/').next_back() == Some(wanted.as_str()))
}
