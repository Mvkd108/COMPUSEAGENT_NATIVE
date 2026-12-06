use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ElementHandle(Vec<u8>);

impl ElementHandle {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self(bytes.into())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for ElementHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ElementHandle({} bytes)", self.0.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Window,
    Pane,
    Group,
    Document,
    Button,
    CheckBox,
    RadioButton,
    ComboBox,
    Edit,
    Link,
    List,
    ListItem,
    Menu,
    MenuBar,
    MenuItem,
    Tab,
    TabItem,
    Tree,
    TreeItem,
    Table,
    Row,
    Cell,
    Slider,
    ScrollBar,
    ToolBar,
    Text,
    Image,
    Heading,
    Other,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Pane => "pane",
            Self::Group => "group",
            Self::Document => "document",
            Self::Button => "button",
            Self::CheckBox => "checkbox",
            Self::RadioButton => "radio",
            Self::ComboBox => "combobox",
            Self::Edit => "edit",
            Self::Link => "link",
            Self::List => "list",
            Self::ListItem => "listitem",
            Self::Menu => "menu",
            Self::MenuBar => "menubar",
            Self::MenuItem => "menuitem",
            Self::Tab => "tablist",
            Self::TabItem => "tab",
            Self::Tree => "tree",
            Self::TreeItem => "treeitem",
            Self::Table => "table",
            Self::Row => "row",
            Self::Cell => "cell",
            Self::Slider => "slider",
            Self::ScrollBar => "scrollbar",
            Self::ToolBar => "toolbar",
            Self::Text => "text",
            Self::Image => "image",
            Self::Heading => "heading",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capability {
    Invoke,
    Focus,
    SetValue,
    Toggle,
    ExpandCollapse,
    Select,
    Scroll,
    ScrollIntoView,
    Navigate,
}

impl Capability {
    pub const ALL: [Self; 9] = [
        Self::Invoke,
        Self::Focus,
        Self::SetValue,
        Self::Toggle,
        Self::ExpandCollapse,
        Self::Select,
        Self::Scroll,
        Self::ScrollIntoView,
        Self::Navigate,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invoke => "invoke",
            Self::Focus => "focus",
            Self::SetValue => "set_value",
            Self::Toggle => "toggle",
            Self::ExpandCollapse => "expand_collapse",
            Self::Select => "select",
            Self::Scroll => "scroll",
            Self::ScrollIntoView => "scroll_into_view",
            Self::Navigate => "navigate",
        }
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Capabilities(u16);

impl Capabilities {
    pub const NONE: Self = Self(0);

    pub fn of(capabilities: &[Capability]) -> Self {
        Self(
            capabilities
                .iter()
                .fold(0, |bits, capability| bits | capability.bit()),
        )
    }

    pub fn contains(self, capability: Capability) -> bool {
        self.0 & capability.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn iter(self) -> impl Iterator<Item = Capability> {
        Capability::ALL
            .into_iter()
            .filter(move |capability| self.contains(*capability))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElementStates {
    pub enabled: bool,
    pub focused: bool,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
}

impl Default for ElementStates {
    fn default() -> Self {
        Self {
            enabled: true,
            focused: false,
            checked: None,
            expanded: None,
            selected: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawElement {
    pub handle: ElementHandle,
    pub depth: u16,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub is_password: bool,
    pub states: ElementStates,
    pub capabilities: Capabilities,
    pub bounds: Bounds,
    pub automation_id: Option<String>,
}

const CARD_WORDS: [&str; 7] = ["cvc", "cvv", "cvn", "csc", "cvc2", "cvv2", "cid"];

const CARD_SQUASHED: [&str; 13] = [
    "cardnumber",
    "cardno",
    "ccnumber",
    "ccnum",
    "creditcard",
    "debitcard",
    "securitycode",
    "cardverification",
    "ccexp",
    "ccsc",
    "expirydate",
    "expirationdate",
    "mmyy",
];

fn names_card_data(text: &str) -> bool {
    let lower = text.to_lowercase();
    let squashed: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| CARD_WORDS.contains(&word))
        || CARD_SQUASHED.iter().any(|cue| squashed.contains(cue))
}

impl RawElement {
    pub fn is_payment_card(&self) -> bool {
        (matches!(self.role, Role::Edit | Role::ComboBox)
            || self.capabilities.contains(Capability::SetValue))
            && (names_card_data(&self.name)
                || self.automation_id.as_deref().is_some_and(names_card_data))
    }

    pub fn is_sealed(&self) -> bool {
        self.is_password || self.is_payment_card()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawSnapshot {
    pub application: String,
    pub elements: Vec<RawElement>,
}
