use compuse_agent::{Capability, ElementHandle, KeyChord, Role};
use compuse_windows::mapping::{
    KeyStroke, PatternAvailability, capabilities, control_type, expand_state,
    handle_from_runtime_id, image_file_name, key_strokes, property, role_for_control_type,
    toggle_state,
};

#[test]
fn every_documented_control_type_maps_to_a_role() {
    for id in 50000..=50040 {
        let role = role_for_control_type(id);
        let expected_other = matches!(
            id,
            control_type::PROGRESS_BAR
                | control_type::CUSTOM
                | control_type::THUMB
                | control_type::TITLE_BAR
                | control_type::SEPARATOR
                | control_type::SEMANTIC_ZOOM
        );
        assert_eq!(role == Role::Other, expected_other, "{id}");
    }
    assert_eq!(
        role_for_control_type(control_type::SPLIT_BUTTON),
        Role::Button
    );
    assert_eq!(role_for_control_type(control_type::HYPERLINK), Role::Link);
    assert_eq!(role_for_control_type(0), Role::Other);
    assert_eq!(role_for_control_type(60000), Role::Other);
}

#[test]
fn capabilities_follow_patterns_and_respect_read_only_and_leaf_nodes() {
    let everything = PatternAvailability {
        invoke: true,
        value: true,
        value_read_only: false,
        toggle: true,
        expand_collapse: true,
        expand_collapse_is_leaf: false,
        selection_item: true,
        scroll: true,
        scroll_item: true,
        keyboard_focusable: true,
    };
    let all: Vec<Capability> = capabilities(everything).iter().collect();
    let expected: Vec<Capability> = Capability::ALL
        .into_iter()
        .filter(|capability| *capability != Capability::Navigate)
        .collect();
    assert_eq!(all, expected);
    assert!(!capabilities(everything).contains(Capability::Navigate));
    let restricted = capabilities(PatternAvailability {
        value_read_only: true,
        expand_collapse_is_leaf: true,
        ..everything
    });
    assert!(!restricted.contains(Capability::SetValue));
    assert!(!restricted.contains(Capability::ExpandCollapse));
    assert!(capabilities(PatternAvailability::default()).is_empty());
}

#[test]
fn states_decode_from_uia_enumerations() {
    assert_eq!(
        (
            toggle_state(0),
            toggle_state(1),
            toggle_state(2),
            toggle_state(-1)
        ),
        (Some(false), Some(true), None, None)
    );
    let expand = [0, 1, 2, 3, 9].map(expand_state);
    assert_eq!(expand, [Some(false), Some(true), Some(true), None, None]);
}

#[test]
fn runtime_ids_become_stable_byte_handles() {
    assert_eq!(
        handle_from_runtime_id(&[42, -1]),
        Some(ElementHandle::new(vec![42, 0, 0, 0, 255, 255, 255, 255]))
    );
    assert_eq!(
        handle_from_runtime_id(&[42, -1]),
        handle_from_runtime_id(&[42, -1])
    );
    assert_ne!(
        handle_from_runtime_id(&[42, 1]),
        handle_from_runtime_id(&[42, 2])
    );
    assert_eq!(handle_from_runtime_id(&[]), None);
}

#[test]
fn image_names_are_lowercase_file_names() {
    assert_eq!(
        image_file_name(r"C:\Windows\System32\Notepad.EXE"),
        "notepad.exe"
    );
    assert_eq!(image_file_name("notepad.exe"), "notepad.exe");
    assert_eq!(image_file_name(r"\\?\C:\Apps\Tool.exe"), "tool.exe");
}

fn strokes(chord: &str) -> Vec<(u16, bool, bool)> {
    key_strokes(&KeyChord::parse(chord).unwrap())
        .into_iter()
        .map(
            |KeyStroke {
                 virtual_key,
                 key_up,
                 extended,
             }| (virtual_key, key_up, extended),
        )
        .collect()
}

#[test]
fn key_chords_press_and_release_in_mirror_order() {
    assert_eq!(
        strokes("enter"),
        [(0x0D, false, false), (0x0D, true, false)]
    );
    assert_eq!(
        strokes("ctrl+shift+t"),
        [
            (0x11, false, false),
            (0x10, false, false),
            (0x54, false, false),
            (0x54, true, false),
            (0x10, true, false),
            (0x11, true, false)
        ]
    );
    assert_eq!(
        strokes("meta+l"),
        [
            (0x5B, false, true),
            (0x4C, false, false),
            (0x4C, true, false),
            (0x5B, true, true)
        ]
    );
}

#[test]
fn key_codes_match_the_virtual_key_table() {
    let cases = [
        ("a", 0x41, false),
        ("z", 0x5A, false),
        ("0", 0x30, false),
        ("9", 0x39, false),
        ("f1", 0x70, false),
        ("f12", 0x7B, false),
        ("tab", 0x09, false),
        ("escape", 0x1B, false),
        ("backspace", 0x08, false),
        ("space", 0x20, false),
        ("delete", 0x2E, true),
        ("up", 0x26, true),
        ("down", 0x28, true),
        ("left", 0x25, true),
        ("right", 0x27, true),
        ("home", 0x24, true),
        ("end", 0x23, true),
        ("pageup", 0x21, true),
        ("pagedown", 0x22, true),
    ];
    for (chord, code, extended) in cases {
        assert_eq!(strokes(chord)[0], (code, false, extended), "{chord}");
    }
}

#[test]
fn every_pressed_key_is_released() {
    for chord in ["ctrl+alt+shift+meta+f4", "shift+tab", "ctrl+a"] {
        let strokes = strokes(chord);
        let presses = strokes.iter().filter(|(_, up, _)| !up).count();
        assert_eq!(presses * 2, strokes.len(), "{chord}");
        for (code, up, _) in &strokes {
            if !up {
                assert!(
                    strokes
                        .iter()
                        .any(|(other, other_up, _)| other == code && *other_up)
                );
            }
        }
    }
}

#[test]
fn cached_properties_never_include_the_value_text() {
    assert!(!property::CACHED.contains(&property::VALUE_VALUE));
    assert!(property::CACHED.contains(&property::IS_PASSWORD));
    assert!(property::CACHED.contains(&property::RUNTIME_ID));
}
