use compuse_agent::{
    Bounds, Capabilities, Capability, ElementHandle, ElementStates, RawElement, RawSnapshot, Role,
};

pub const APPLICATION: &str = "desktop:ubuntu";

const STATE: &str = "https://accessibility.ubuntu.example.org/ns/state";
const COMPONENT: &str = "https://accessibility.ubuntu.example.org/ns/component";
const VALUE: &str = "https://accessibility.ubuntu.example.org/ns/value";
const ACTION: &str = "https://accessibility.ubuntu.example.org/ns/action";
const ATTRIBUTE: &str = "https://accessibility.ubuntu.example.org/ns/attributes";

const MAX_DEPTH: u16 = 64;
const REPLACEABLE_DOCUMENTS: [&str; 1] = ["document-text"];
const MAX_TEXT_CHARS: usize = 4_000;

struct Kind {
    role: Role,
    clickable: bool,
    toggles: bool,
    selectable: bool,
    scrolls: bool,
}

fn kind(tag: &str) -> Kind {
    let base = |role| Kind {
        role,
        clickable: false,
        toggles: false,
        selectable: false,
        scrolls: false,
    };
    let click = |role| Kind {
        clickable: true,
        ..base(role)
    };
    let toggle = |role| Kind {
        clickable: true,
        toggles: true,
        ..base(role)
    };
    let select = |role| Kind {
        clickable: true,
        selectable: true,
        ..base(role)
    };
    match tag {
        "push-button" | "button" => click(Role::Button),
        "toggle-button" => toggle(Role::Button),
        "check-box" | "check-menu-item" => toggle(Role::CheckBox),
        "radio-button" | "radio-menu-item" => select(Role::RadioButton),
        "combo-box" => click(Role::ComboBox),
        "text" | "entry" | "password-text" | "spin-button" | "editbar" => base(Role::Edit),
        "link" => click(Role::Link),
        "list" | "list-box" => base(Role::List),
        "list-item" => select(Role::ListItem),
        "menu" => click(Role::Menu),
        "menu-bar" => base(Role::MenuBar),
        "menu-item" | "tearoff-menu-item" => click(Role::MenuItem),
        "page-tab-list" => base(Role::Tab),
        "page-tab" => select(Role::TabItem),
        "tree" | "tree-table" => base(Role::Tree),
        "tree-item" => select(Role::TreeItem),
        "table" => base(Role::Table),
        "table-row" => base(Role::Row),
        "table-cell"
        | "column-header"
        | "row-header"
        | "table-column-header"
        | "table-row-header" => select(Role::Cell),
        "slider" => base(Role::Slider),
        "scroll-bar" => base(Role::ScrollBar),
        "tool-bar" | "status-bar" => base(Role::ToolBar),
        "label" | "static" | "paragraph" | "caption" | "description-term" | "description-value"
        | "notification" | "alert" | "tooltip" => base(Role::Text),
        "heading" => base(Role::Heading),
        "image" | "icon" => base(Role::Image),
        "frame" | "window" | "dialog" | "file-chooser" => base(Role::Window),
        "scroll-pane" | "viewport" => Kind {
            scrolls: true,
            ..base(Role::Pane)
        },
        "panel" | "filler" | "split-pane" | "layered-pane" | "glass-pane" | "root-pane"
        | "option-pane" | "internal-frame" | "desktop-frame" => base(Role::Pane),
        "section" | "form" | "grouping" | "landmark" | "block-quote" | "article" => {
            base(Role::Group)
        }
        "terminal" => base(Role::Document),
        tag if tag.starts_with("document") => Kind {
            scrolls: true,
            ..base(Role::Document)
        },
        _ => base(Role::Other),
    }
}

fn pair(text: &str) -> Option<(i32, i32)> {
    let inner = text.trim().strip_prefix('(')?.strip_suffix(')')?;
    let (first, second) = inner.split_once(',')?;
    Some((first.trim().parse().ok()?, second.trim().parse().ok()?))
}

fn state(node: &roxmltree::Node<'_, '_>, name: &str) -> bool {
    node.attribute((STATE, name)) == Some("true")
}

fn handle(bounds: Bounds, index: u32) -> ElementHandle {
    let mut bytes = Vec::with_capacity(20);
    for part in [bounds.x, bounds.y, bounds.width, bounds.height] {
        bytes.extend_from_slice(&part.to_le_bytes());
    }
    bytes.extend_from_slice(&index.to_le_bytes());
    ElementHandle::new(bytes)
}

pub fn bounds_of(handle: &ElementHandle) -> Option<Bounds> {
    let bytes = handle.as_bytes();
    if bytes.len() != 20 {
        return None;
    }
    let part = |index: usize| {
        let slice: [u8; 4] = bytes[index * 4..index * 4 + 4].try_into().ok()?;
        Some(i32::from_le_bytes(slice))
    };
    Some(Bounds {
        x: part(0)?,
        y: part(1)?,
        width: part(2)?,
        height: part(3)?,
    })
}

fn clipped(text: &str) -> String {
    text.chars()
        .filter(|c| *c != '\u{fffc}' && *c != '\u{fffd}')
        .take(MAX_TEXT_CHARS)
        .collect()
}

fn element(node: &roxmltree::Node<'_, '_>, depth: u16, index: u32) -> Option<RawElement> {
    let tag = node.tag_name().name();
    let kind = kind(tag);
    let password = tag == "password-text";
    let bounds = match (
        node.attribute((COMPONENT, "screencoord")).and_then(pair),
        node.attribute((COMPONENT, "size")).and_then(pair),
    ) {
        (Some((x, y)), Some((width, height))) if width > 0 && height > 0 => Some(Bounds {
            x,
            y,
            width,
            height,
        }),
        _ => None,
    };
    let enabled = state(node, "enabled") || state(node, "sensitive");
    let editable = state(node, "editable")
        && (kind.role != Role::Document || REPLACEABLE_DOCUMENTS.contains(&tag))
        || matches!(tag, "entry" | "password-text" | "spin-button");
    let pointer = bounds.is_some() && enabled;
    let has_action = |name: &str| node.attribute((ACTION, name)).is_some();
    let clickable = kind.clickable
        || has_action("click_desc")
        || has_action("press_desc")
        || has_action("activate_desc")
        || has_action("jump_desc");
    let expandable = state(node, "expandable");
    let candidates = [
        (pointer && clickable, Capability::Invoke),
        (
            pointer && (editable || state(node, "focusable")),
            Capability::Focus,
        ),
        (pointer && editable && !password, Capability::SetValue),
        (pointer && kind.toggles, Capability::Toggle),
        (pointer && expandable, Capability::ExpandCollapse),
        (
            pointer && kind.selectable && state(node, "selectable"),
            Capability::Select,
        ),
        (bounds.is_some() && kind.scrolls, Capability::Scroll),
    ];
    let capabilities: Vec<Capability> = candidates
        .into_iter()
        .filter_map(|(present, capability)| present.then_some(capability))
        .collect();
    let text = clipped(node.text().unwrap_or_default().trim());
    let mut name = clipped(node.attribute("name").unwrap_or_default().trim());
    let carries_value = editable || kind.role == Role::Document;
    if name.is_empty() && !carries_value {
        name = text.clone();
    }
    if password {
        name.clear();
    }
    let value = if password {
        None
    } else if carries_value {
        Some(text)
    } else {
        node.attribute((VALUE, "value")).map(clipped)
    };
    if capabilities.is_empty() && name.is_empty() && value.as_deref().is_none_or(str::is_empty) {
        return None;
    }
    Some(RawElement {
        handle: handle(bounds.unwrap_or_default(), index),
        depth,
        role: if editable && matches!(kind.role, Role::Other | Role::Pane | Role::Group) {
            Role::Edit
        } else {
            kind.role
        },
        name,
        value,
        is_password: password,
        states: ElementStates {
            enabled,
            focused: state(node, "focused"),
            checked: (kind.toggles || state(node, "checkable")).then(|| state(node, "checked")),
            expanded: expandable.then(|| state(node, "expanded")),
            selected: state(node, "selectable").then(|| state(node, "selected")),
        },
        capabilities: Capabilities::of(&capabilities),
        bounds: bounds.unwrap_or_default(),
        automation_id: node.attribute((ATTRIBUTE, "id")).map(str::to_owned),
    })
}

fn visible(node: &roxmltree::Node<'_, '_>) -> bool {
    state(node, "showing") && state(node, "visible")
}

fn walk(
    node: roxmltree::Node<'_, '_>,
    depth: u16,
    elements: &mut Vec<RawElement>,
    index: &mut u32,
) {
    if depth > MAX_DEPTH {
        return;
    }
    for child in node.children().filter(roxmltree::Node::is_element) {
        if child.tag_name().name() == "application" {
            walk(child, depth, elements, index);
            continue;
        }
        if !visible(&child) {
            continue;
        }
        *index += 1;
        match element(&child, depth, *index) {
            Some(element) => {
                elements.push(element);
                walk(child, depth + 1, elements, index);
            }
            None => walk(child, depth, elements, index),
        }
    }
}

pub fn parse_tree(xml: &str) -> Result<RawSnapshot, String> {
    let document = roxmltree::Document::parse(xml).map_err(|error| error.to_string())?;
    let mut elements = Vec::new();
    let mut index = 0;
    walk(document.root_element(), 0, &mut elements, &mut index);
    Ok(RawSnapshot {
        application: APPLICATION.to_owned(),
        elements,
    })
}
