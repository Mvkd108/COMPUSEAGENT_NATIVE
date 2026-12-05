use compuse_agent::{Capability, Command, Role};
use compuse_atspi::mapping::{
    NodeFacts, action_for, application_matches, capabilities, decode_handle, element_states,
    encode_handle, has_state, interface, is_password, role, role_for, state,
};

fn bits(states: &[u32]) -> Vec<u32> {
    let mut words = vec![0u32; 2];
    for bit in states {
        words[(*bit / 32) as usize] |= 1 << (bit % 32);
    }
    words
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn states_are_read_from_the_two_word_bitset() {
    let words = bits(&[state::ENABLED, state::FOCUSED, state::CHECKABLE]);
    assert!(has_state(&words, state::ENABLED));
    assert!(has_state(&words, state::CHECKABLE));
    assert!(!has_state(&words, state::CHECKED));
    assert!(!has_state(&[], state::ENABLED));
    let states = element_states(role::CHECK_BOX, &words);
    assert!(states.enabled && states.focused);
    assert_eq!(states.checked, Some(false));
    assert_eq!(states.expanded, None);
}

#[test]
fn roles_map_onto_the_planner_vocabulary() {
    assert_eq!(role_for(role::PUSH_BUTTON), Role::Button);
    assert_eq!(role_for(role::ENTRY), Role::Edit);
    assert_eq!(role_for(role::PASSWORD_TEXT), Role::Edit);
    assert_eq!(role_for(role::DOCUMENT_WEB), Role::Document);
    assert_eq!(role_for(role::FRAME), Role::Window);
    assert_eq!(role_for(9999), Role::Other);
    assert!(is_password(role::PASSWORD_TEXT));
    assert!(!is_password(role::ENTRY));
}

#[test]
fn capabilities_follow_interfaces_states_and_actions() {
    let button = NodeFacts {
        role: role::PUSH_BUTTON,
        states: &bits(&[state::ENABLED, state::FOCUSABLE]),
        interfaces: &strings(&[
            interface::ACCESSIBLE,
            interface::ACTION,
            interface::COMPONENT,
        ]),
        actions: &strings(&["click"]),
    };
    let caps = capabilities(&button);
    assert!(caps.contains(Capability::Invoke));
    assert!(caps.contains(Capability::Focus));
    assert!(!caps.contains(Capability::SetValue));

    let check = NodeFacts {
        role: role::CHECK_BOX,
        states: &bits(&[state::ENABLED]),
        interfaces: &strings(&[interface::ACTION]),
        actions: &strings(&["click"]),
    };
    let caps = capabilities(&check);
    assert!(caps.contains(Capability::Toggle));
    assert!(!caps.contains(Capability::Invoke));

    let entry = NodeFacts {
        role: role::ENTRY,
        states: &bits(&[state::ENABLED, state::EDITABLE, state::FOCUSABLE]),
        interfaces: &strings(&[
            interface::EDITABLE_TEXT,
            interface::TEXT,
            interface::COMPONENT,
            interface::ACTION,
        ]),
        actions: &strings(&["activate"]),
    };
    let caps = capabilities(&entry);
    assert!(caps.contains(Capability::SetValue));
    assert!(!caps.contains(Capability::Invoke));

    let read_only = NodeFacts {
        states: &bits(&[state::ENABLED, state::EDITABLE, state::READ_ONLY]),
        ..entry
    };
    assert!(!capabilities(&read_only).contains(Capability::SetValue));

    let label = NodeFacts {
        role: role::LABEL,
        states: &bits(&[state::ENABLED]),
        interfaces: &strings(&[interface::COMPONENT, interface::TEXT]),
        actions: &[],
    };
    assert!(capabilities(&label).is_empty());
}

#[test]
fn commands_pick_the_matching_action_by_name() {
    let actions = strings(&["activate", "expand or contract", "click"]);
    assert_eq!(action_for(&Command::Invoke, &actions), Some(2));
    assert_eq!(action_for(&Command::Expand, &actions), Some(1));
    assert_eq!(action_for(&Command::Toggle, &strings(&["toggle"])), Some(0));
    assert_eq!(action_for(&Command::Invoke, &strings(&["custom"])), Some(0));
    assert_eq!(action_for(&Command::Invoke, &[]), None);
    assert_eq!(action_for(&Command::Focus, &actions), None);
}

#[test]
fn handles_round_trip_and_reject_garbage() {
    let handle = encode_handle(":1.42", "/org/a11y/atspi/accessible/17");
    assert_eq!(
        decode_handle(&handle),
        Some((":1.42", "/org/a11y/atspi/accessible/17"))
    );
    assert_eq!(
        decode_handle(&compuse_agent::ElementHandle::new(vec![1, 2])),
        None
    );
    assert_eq!(decode_handle(&encode_handle(":1.1", "relative")), None);
}

#[test]
fn applications_match_by_name() {
    assert!(application_matches(
        "gtk3-widget-factory",
        "gtk3-widget-factory"
    ));
    assert!(application_matches("Gedit", "gedit"));
    assert!(!application_matches("", "gedit"));
    assert!(!application_matches("edit", "gedit"));
}

#[test]
fn an_application_root_without_states_is_enabled() {
    assert!(element_states(role::APPLICATION, &[0, 0]).enabled);
    assert!(!element_states(role::FRAME, &[0, 0]).enabled);
}
