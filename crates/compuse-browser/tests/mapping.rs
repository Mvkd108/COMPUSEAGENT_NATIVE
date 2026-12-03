use std::collections::{HashMap, HashSet};

use compuse_agent::{Capability, KeyChord, Role};
use compuse_browser::{
    BrowserNode, document_order, has_sealed_ancestor, key_events, node_to_element,
};
use serde_json::json;

fn node(id: &str, parent: Option<&str>, children: &[&str], role: &str, name: &str) -> BrowserNode {
    BrowserNode {
        id: id.to_owned(),
        parent: parent.map(str::to_owned),
        children: children.iter().map(|child| (*child).to_owned()).collect(),
        role: role.to_owned(),
        name: name.to_owned(),
        backend_id: Some(id.len() as i64 + 10),
        ..BrowserNode::default()
    }
}

#[test]
fn parsing_reads_ax_properties() {
    let parsed = BrowserNode::parse(&json!({
        "nodeId": "7", "ignored": false, "parentId": "1", "childIds": ["8"], "backendDOMNodeId": 42,
        "role": {"type": "role", "value": "checkbox"},
        "name": {"type": "computedString", "value": "Remember me"},
        "properties": [
            {"name": "focusable", "value": {"type": "booleanOrUndefined", "value": true}},
            {"name": "checked", "value": {"type": "tristate", "value": "true"}},
            {"name": "disabled", "value": {"type": "boolean", "value": true}},
            {"name": "editable", "value": {"type": "token", "value": "plaintext"}}
        ]
    }))
    .unwrap();
    assert_eq!(
        (
            parsed.role.as_str(),
            parsed.name.as_str(),
            parsed.backend_id
        ),
        ("checkbox", "Remember me", Some(42))
    );
    assert!(parsed.focusable && parsed.disabled && parsed.editable);
    assert_eq!(parsed.checked, Some(true));
}

#[test]
fn ignored_nodes_are_skipped_but_their_children_kept_in_order() {
    let nodes = vec![
        node("1", None, &["2", "5"], "RootWebArea", "Page"),
        node("2", Some("1"), &["3", "4"], "generic", ""),
        BrowserNode {
            ignored: true,
            ..node("x", None, &[], "none", "")
        },
        node("3", Some("2"), &[], "button", "A"),
        node("4", Some("2"), &[], "button", "B"),
        node("5", Some("1"), &[], "link", "C"),
    ];
    let mut nodes = nodes;
    nodes[1].ignored = true;
    let order: Vec<(&str, u16)> = document_order(&nodes)
        .into_iter()
        .map(|(node, depth)| (node.name.as_str(), depth))
        .collect();
    assert_eq!(order, [("Page", 0), ("A", 1), ("B", 1), ("C", 1)]);
}

#[test]
fn sealing_crosses_ignored_ancestors() {
    let parents: HashMap<&str, &str> = [
        ("inner", "ignored"),
        ("ignored", "field"),
        ("field", "root"),
    ]
    .into_iter()
    .collect();
    let sealed: HashSet<&str> = ["field"].into_iter().collect();
    assert!(has_sealed_ancestor("inner", &parents, &sealed));
    assert!(has_sealed_ancestor("ignored", &parents, &sealed));
    assert!(!has_sealed_ancestor("field", &parents, &sealed));
}

#[test]
fn elements_get_roles_capabilities_and_password_redaction() {
    let button = node_to_element(&node("1", None, &[], "button", "Save"), 0, false).unwrap();
    assert_eq!(button.role, Role::Button);
    assert!(button.capabilities.contains(Capability::Invoke));
    let mut field = node("2", None, &[], "textbox", "Password");
    field.editable = true;
    field.value = Some("hunter2".to_owned());
    let password = node_to_element(&field, 0, true).unwrap();
    assert!(password.is_password && password.name.is_empty() && password.value.is_none());
    let mut rich = node("3", None, &[], "generic", "Notes");
    rich.editable = true;
    assert_eq!(node_to_element(&rich, 0, false).unwrap().role, Role::Edit);
    assert!(node_to_element(&node("4", None, &[], "InlineTextBox", "x"), 0, false).is_none());
    let disclosure = node_to_element(
        &node("5", None, &[], "DisclosureTriangle", "More"),
        0,
        false,
    )
    .unwrap();
    assert_eq!(disclosure.role, Role::Button);
}

#[test]
fn key_events_follow_cdp_modifier_bits_and_release_everything() {
    let events = key_events(&KeyChord::parse("ctrl+shift+a").unwrap());
    let summary: Vec<(String, String, i64)> = events
        .iter()
        .map(|event| {
            (
                event["type"].as_str().unwrap().to_owned(),
                event["key"].as_str().unwrap().to_owned(),
                event["modifiers"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("rawKeyDown".to_owned(), "Control".to_owned(), 2),
            ("rawKeyDown".to_owned(), "Shift".to_owned(), 10),
            ("rawKeyDown".to_owned(), "A".to_owned(), 10),
            ("keyUp".to_owned(), "A".to_owned(), 10),
            ("keyUp".to_owned(), "Shift".to_owned(), 2),
            ("keyUp".to_owned(), "Control".to_owned(), 0),
        ]
    );
    let enter = key_events(&KeyChord::parse("enter").unwrap());
    assert_eq!(enter[0]["type"], "keyDown");
    assert_eq!(enter[0]["text"], "\r");
    let plain = key_events(&KeyChord::parse("a").unwrap());
    assert_eq!(plain[0]["text"], "a");
    assert!(
        key_events(&KeyChord::parse("ctrl+a").unwrap())[1]
            .get("text")
            .is_none()
    );
}
