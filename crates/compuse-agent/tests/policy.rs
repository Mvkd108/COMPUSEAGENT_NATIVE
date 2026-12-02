use compuse_agent::{
    Capabilities, Command, ElementHandle, ElementStates, KeyChord, Policy, RawElement, Risk, Role,
    derive_risk,
};

fn named(name: &str) -> RawElement {
    RawElement {
        handle: ElementHandle::new(vec![1]),
        depth: 0,
        role: Role::Button,
        name: name.to_owned(),
        value: None,
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::NONE,
        bounds: Default::default(),
        automation_id: None,
    }
}

fn key(chord: &str) -> Risk {
    derive_risk(&Command::Key(KeyChord::parse(chord).unwrap()), None)
}

#[test]
fn key_chords_are_classified() {
    for chord in [
        "enter",
        "tab",
        "shift+tab",
        "escape",
        "down",
        "pagedown",
        "a",
        "shift+a",
        "backspace",
        "ctrl+l",
        "ctrl+f",
        "meta+a",
        "cmd+z",
    ] {
        assert_eq!(key(chord), Risk::None, "{chord}");
    }
    for chord in ["ctrl+c", "ctrl+v", "meta+x"] {
        assert_eq!(key(chord), Risk::External, "{chord}");
    }
    for chord in [
        "delete",
        "ctrl+w",
        "alt+f4",
        "ctrl+shift+a",
        "ctrl+meta+l",
        "ctrl+alt+delete",
        "meta+q",
        "f5",
    ] {
        let expected = if chord == "f5" {
            Risk::None
        } else {
            Risk::Destructive
        };
        assert_eq!(key(chord), expected, "{chord}");
    }
}

#[test]
fn names_raise_risk_on_whole_words_only() {
    let cases = [
        ("Delete account", Risk::Destructive),
        ("Move to Trash", Risk::Destructive),
        ("Place order", Risk::Financial),
        ("Border color", Risk::None),
        ("Post", Risk::External),
        ("Poster", Risk::None),
        ("Sign in with Google", Risk::Credential),
        ("Signing", Risk::None),
        ("PAY NOW", Risk::Financial),
        ("Display settings", Risk::None),
        ("Send & delete", Risk::Destructive),
        ("", Risk::None),
        ("Envoyer", Risk::None),
    ];
    for (name, expected) in cases {
        assert_eq!(
            derive_risk(&Command::Invoke, Some(&named(name))),
            expected,
            "{name}"
        );
    }
}

#[test]
fn only_invoke_toggle_and_select_read_names() {
    let element = named("Delete everything");
    assert_eq!(
        derive_risk(&Command::Toggle, Some(&element)),
        Risk::Destructive
    );
    assert_eq!(
        derive_risk(&Command::Select, Some(&element)),
        Risk::Destructive
    );
    assert_eq!(derive_risk(&Command::Focus, Some(&element)), Risk::None);
    assert_eq!(
        derive_risk(&Command::SetValue("x".to_owned()), Some(&element)),
        Risk::None
    );
}

#[test]
fn application_allowlist_is_case_insensitive_and_exact() {
    let policy = Policy::new(["Notes.exe", "com.apple.Notes"]);
    assert!(policy.allows_application("notes.EXE"));
    assert!(policy.allows_application("com.apple.notes"));
    assert!(!policy.allows_application("notes"));
    assert!(!policy.allows_application("notes.exe.evil"));
}

#[test]
fn key_chords_parse_strictly() {
    assert_eq!(
        KeyChord::parse("Ctrl+Shift+F12").unwrap().to_string(),
        "ctrl+shift+f12"
    );
    assert_eq!(KeyChord::parse("cmd+l").unwrap().to_string(), "meta+l");
    for bad in [
        "",
        "ctrl+",
        "+a",
        "ctrl+ctrl+a",
        "hyper+a",
        "f13",
        "f0",
        "f01",
        "ab",
        "ctrl+é",
        "ctrl+a+b",
    ] {
        assert!(KeyChord::parse(bad).is_err(), "{bad}");
    }
}
