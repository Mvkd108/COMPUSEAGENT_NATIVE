use std::collections::HashMap;

use compuse_agent::{Capability, Key, KeyChord, Role};
use compuse_macos::mapping::{
    HandleRegistry, attribute, capabilities, checked_from_value, event_flags, is_password,
    role_for, virtual_key,
};

#[test]
fn roles_map_from_documented_ax_role_strings() {
    let cases = [
        ("AXButton", Role::Button),
        ("AXPopUpButton", Role::Button),
        ("AXCheckBox", Role::CheckBox),
        ("AXRadioButton", Role::RadioButton),
        ("AXTextField", Role::Edit),
        ("AXTextArea", Role::Edit),
        ("AXComboBox", Role::ComboBox),
        ("AXStaticText", Role::Text),
        ("AXWindow", Role::Window),
        ("AXTable", Role::Table),
        ("AXRow", Role::Row),
        ("AXOutline", Role::Tree),
        ("AXMenuItem", Role::MenuItem),
        ("AXSomethingNew", Role::Other),
    ];
    for (name, role) in cases {
        assert_eq!(role_for(name), role, "{name}");
    }
}

#[test]
fn secure_text_fields_are_passwords_and_never_writable() {
    assert!(is_password(Some("AXSecureTextField")));
    assert!(!is_password(Some("AXSearchField")));
    assert!(!is_password(None));
    assert!(!capabilities("AXTextField", true, false, false).contains(Capability::SetValue));
    assert!(capabilities("AXTextField", false, false, false).contains(Capability::SetValue));
}

#[test]
fn capabilities_and_checkbox_state() {
    let checkbox = capabilities("AXCheckBox", false, false, false);
    assert!(checkbox.contains(Capability::Invoke) && checkbox.contains(Capability::Toggle));
    assert!(capabilities("AXRow", false, true, true).contains(Capability::ExpandCollapse));
    assert!(capabilities("AXStaticText", false, false, false).is_empty());
    assert_eq!(checked_from_value("AXCheckBox", Some(1)), Some(true));
    assert_eq!(checked_from_value("AXCheckBox", Some(0)), Some(false));
    assert_eq!(checked_from_value("AXTextField", Some(1)), None);
}

#[test]
fn key_codes_match_the_carbon_events_header() {
    let cases = [
        (Key::Letter('a'), 0x00),
        (Key::Letter('z'), 0x06),
        (Key::Letter('q'), 0x0C),
        (Key::Letter('m'), 0x2E),
        (Key::Digit('0'), 0x1D),
        (Key::Digit('5'), 0x17),
        (Key::Enter, 0x24),
        (Key::Tab, 0x30),
        (Key::Escape, 0x35),
        (Key::Backspace, 0x33),
        (Key::Delete, 0x75),
        (Key::Left, 0x7B),
        (Key::Up, 0x7E),
        (Key::Function(1), 0x7A),
        (Key::Function(12), 0x6F),
    ];
    for (key, code) in cases {
        assert_eq!(virtual_key(key), Some(code), "{key:?}");
    }
    for letter in 'a'..='z' {
        assert!(virtual_key(Key::Letter(letter)).is_some(), "{letter}");
    }
}

#[test]
fn chords_become_core_graphics_event_flags() {
    assert_eq!(event_flags(&KeyChord::parse("a").unwrap()), 0);
    assert_eq!(
        event_flags(&KeyChord::parse("meta+shift+z").unwrap()),
        1_048_576 | 131_072
    );
    assert_eq!(
        event_flags(&KeyChord::parse("ctrl+alt+delete").unwrap()),
        262_144 | 524_288
    );
}

#[test]
fn registry_keeps_ids_stable_and_forgets_dead_elements() {
    let mut registry: HandleRegistry<String> = HandleRegistry::default();
    let first = registry.assign(&"button".to_owned());
    let again = registry.assign(&"button".to_owned());
    let other = registry.assign(&"field".to_owned());
    assert_eq!(first, again);
    assert_ne!(first, other);
    let live: HashMap<u64, String> = [(
        HandleRegistry::<String>::id(&other).unwrap(),
        "field".to_owned(),
    )]
    .into_iter()
    .collect();
    registry.retain(&live);
    let reborn = registry.assign(&"button".to_owned());
    assert_ne!(reborn, first);
}

#[test]
fn batch_never_includes_the_value_attribute() {
    assert!(!attribute::BATCH.contains(&attribute::VALUE));
    assert!(attribute::BATCH.contains(&attribute::SUBROLE));
}
