use std::collections::{HashMap, HashSet};

use compuse_agent::{
    Bounds, Capabilities, Capability, ElementHandle, ElementStates, RawElement, Role,
};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserNode {
    pub id: String,
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub ignored: bool,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub backend_id: Option<i64>,
    pub focusable: bool,
    pub focused: bool,
    pub disabled: bool,
    pub editable: bool,
    pub readonly: bool,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
}

fn text(value: &Value) -> Option<String> {
    match &value["value"] {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn flag(value: &Value) -> Option<bool> {
    match &value["value"] {
        Value::Bool(flag) => Some(*flag),
        Value::String(text) if text == "true" => Some(true),
        Value::String(text) if text == "false" => Some(false),
        _ => None,
    }
}

impl BrowserNode {
    pub fn parse(value: &Value) -> Option<Self> {
        let mut node = Self {
            id: value["nodeId"].as_str()?.to_owned(),
            parent: value["parentId"].as_str().map(str::to_owned),
            children: value["childIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|child| child.as_str().map(str::to_owned))
                .collect(),
            ignored: value["ignored"].as_bool().unwrap_or(false),
            role: text(&value["role"]).unwrap_or_default(),
            name: text(&value["name"]).unwrap_or_default(),
            value: text(&value["value"]).filter(|text| !text.is_empty()),
            backend_id: value["backendDOMNodeId"].as_i64(),
            ..Self::default()
        };
        for property in value["properties"].as_array().into_iter().flatten() {
            let state = &property["value"];
            match property["name"].as_str().unwrap_or("") {
                "focusable" => node.focusable = flag(state) == Some(true),
                "focused" => node.focused = flag(state) == Some(true),
                "disabled" => node.disabled = flag(state) == Some(true),
                "editable" => node.editable = text(state).is_some_and(|kind| kind != "false"),
                "readonly" => node.readonly = flag(state) == Some(true),
                "checked" | "pressed" => node.checked = flag(state),
                "expanded" => node.expanded = flag(state),
                "selected" => node.selected = flag(state),
                _ => {}
            }
        }
        Some(node)
    }
}

pub fn document_order(nodes: &[BrowserNode]) -> Vec<(&BrowserNode, u16)> {
    let by_id: HashMap<&str, &BrowserNode> =
        nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let mut ordered = Vec::with_capacity(nodes.len());
    let mut visited: HashSet<&str> = HashSet::new();
    let roots = nodes.iter().filter(|node| {
        node.parent
            .as_deref()
            .is_none_or(|parent| !by_id.contains_key(parent))
    });
    let mut pending: Vec<(&BrowserNode, u16)> = roots.map(|node| (node, 0)).collect();
    pending.reverse();
    while let Some((node, depth)) = pending.pop() {
        if !visited.insert(node.id.as_str()) {
            continue;
        }
        let child_depth = if node.ignored {
            depth
        } else {
            depth.saturating_add(1)
        };
        if !node.ignored {
            ordered.push((node, depth));
        }
        for child in node
            .children
            .iter()
            .rev()
            .filter_map(|id| by_id.get(id.as_str()))
        {
            pending.push((child, child_depth));
        }
    }
    ordered
}

fn role(name: &str) -> Role {
    match name {
        "button" | "PopUpButton" | "DisclosureTriangle" => Role::Button,
        "link" => Role::Link,
        "textbox" | "searchbox" | "TextField" => Role::Edit,
        "checkbox" | "switch" | "menuitemcheckbox" => Role::CheckBox,
        "radio" | "menuitemradio" => Role::RadioButton,
        "combobox" => Role::ComboBox,
        "list" | "listbox" => Role::List,
        "listitem" | "option" => Role::ListItem,
        "menu" => Role::Menu,
        "menubar" => Role::MenuBar,
        "menuitem" => Role::MenuItem,
        "tablist" => Role::Tab,
        "tab" => Role::TabItem,
        "tree" => Role::Tree,
        "treeitem" => Role::TreeItem,
        "table" | "grid" | "treegrid" => Role::Table,
        "row" => Role::Row,
        "cell" | "gridcell" | "columnheader" | "rowheader" => Role::Cell,
        "slider" | "spinbutton" => Role::Slider,
        "scrollbar" => Role::ScrollBar,
        "toolbar" => Role::ToolBar,
        "heading" => Role::Heading,
        "StaticText" | "paragraph" | "status" | "alert" | "LabelText" => Role::Text,
        "img" | "image" => Role::Image,
        "RootWebArea" | "document" | "WebArea" => Role::Document,
        "dialog" | "alertdialog" | "group" | "region" | "navigation" | "main" | "form"
        | "search" | "banner" | "contentinfo" | "complementary" | "article" | "section" => {
            Role::Group
        }
        "generic" | "none" | "Section" | "Pane" => Role::Pane,
        _ => Role::Other,
    }
}

const SKIPPED_ROLES: [&str; 3] = ["InlineTextBox", "LineBreak", "ListMarker"];

pub fn is_text_field(node: &BrowserNode) -> bool {
    node.editable
}

pub fn has_sealed_ancestor(
    id: &str,
    parents: &HashMap<&str, &str>,
    sealed: &HashSet<&str>,
) -> bool {
    let mut current = id;
    for _ in 0..512 {
        match parents.get(current) {
            Some(parent) if sealed.contains(parent) => return true,
            Some(parent) => current = parent,
            None => return false,
        }
    }
    false
}

pub fn handle_for(backend_id: i64) -> ElementHandle {
    ElementHandle::new(backend_id.to_le_bytes().to_vec())
}

pub fn backend_id(handle: &ElementHandle) -> Option<i64> {
    handle.as_bytes().try_into().ok().map(i64::from_le_bytes)
}

pub fn node_to_element(node: &BrowserNode, depth: u16, password: bool) -> Option<RawElement> {
    if SKIPPED_ROLES.contains(&node.role.as_str()) {
        return None;
    }
    let backend_id = node.backend_id?;
    let kind = node.role.as_str();
    let clickable = matches!(
        kind,
        "button"
            | "PopUpButton"
            | "DisclosureTriangle"
            | "link"
            | "menuitem"
            | "menuitemcheckbox"
            | "menuitemradio"
            | "tab"
            | "treeitem"
            | "option"
            | "radio"
            | "combobox"
            | "checkbox"
            | "switch"
    );
    let writable = node.editable && !node.readonly;
    let candidates = [
        (clickable, Capability::Invoke),
        (node.focusable, Capability::Focus),
        (writable, Capability::SetValue),
        (
            matches!(kind, "checkbox" | "switch" | "menuitemcheckbox"),
            Capability::Toggle,
        ),
        (node.expanded.is_some(), Capability::ExpandCollapse),
        (
            node.selected.is_some() || matches!(kind, "option" | "tab" | "treeitem"),
            Capability::Select,
        ),
        (kind == "RootWebArea", Capability::Scroll),
        (kind == "RootWebArea", Capability::Navigate),
        (clickable || writable, Capability::ScrollIntoView),
    ];
    let capabilities: Vec<Capability> = candidates
        .into_iter()
        .filter_map(|(present, capability)| present.then_some(capability))
        .collect();
    Some(RawElement {
        handle: handle_for(backend_id),
        depth,
        role: if writable && matches!(role(kind), Role::Other | Role::Pane | Role::Group) {
            Role::Edit
        } else {
            role(kind)
        },
        name: if password {
            String::new()
        } else {
            node.name.clone()
        },
        value: if password || !writable {
            None
        } else {
            Some(node.value.clone().unwrap_or_default())
        },
        is_password: password,
        states: ElementStates {
            enabled: !node.disabled,
            focused: node.focused,
            checked: node.checked,
            expanded: node.expanded,
            selected: node.selected,
        },
        capabilities: Capabilities::of(&capabilities),
        bounds: Bounds::default(),
        automation_id: None,
    })
}
