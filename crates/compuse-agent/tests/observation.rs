mod support;

use compuse_agent::{
    Backend, Capabilities, Capability, ElementHandle, ElementRef, ElementStates, ObservationBudget,
    RawElement, RawSnapshot, Role, Snapshot, SnapshotId,
};
use support::FakeApp;

fn element(id: u16, name: &str, capabilities: &[Capability]) -> RawElement {
    RawElement {
        handle: ElementHandle::new(id.to_le_bytes().to_vec()),
        depth: 1,
        role: if capabilities.is_empty() {
            Role::Text
        } else {
            Role::Button
        },
        name: name.to_owned(),
        value: None,
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(capabilities),
        bounds: Default::default(),
        automation_id: None,
    }
}

#[test]
fn rendering_lists_refs_roles_names_states_and_actions() {
    let snapshot = Snapshot::build(
        SnapshotId(1),
        FakeApp::new().snapshot().unwrap(),
        ObservationBudget::default(),
    );
    let rendered = snapshot.render();
    let expected = [
        "snapshot s1 app \"notes.exe\" elements 7 dropped 1",
        "e1 window \"Notes\"",
        " e2 edit \"Search notes\" value=\"\" {focus,set_value}",
        " e3 checkbox \"Remember me\" [unchecked] {toggle}",
        " e4 button \"Search\" {invoke}",
        " e5 button \"Delete account\" {invoke}",
        " e6 edit password {focus,set_value}",
        " e7 button \"Next\" [disabled] {invoke}",
    ];
    assert_eq!(rendered.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn elements_without_automation_ids_or_with_duplicate_names_are_kept() {
    let raw = RawSnapshot {
        application: "a".to_owned(),
        elements: vec![
            element(1, "OK", &[Capability::Invoke]),
            element(2, "OK", &[Capability::Invoke]),
        ],
    };
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    assert_eq!(snapshot.elements().len(), 2);
    assert_ne!(
        snapshot.elements()[0].raw.handle,
        snapshot.elements()[1].raw.handle
    );
}

#[test]
fn unnamed_read_only_text_with_a_value_is_observed() {
    let mut display = element(1, "", &[]);
    display.value = Some("12".to_owned());
    let mut sensitive = element(2, "", &[]);
    sensitive.value = Some("withheld".to_owned());
    sensitive.is_password = true;
    let mut blank = element(3, "", &[]);
    blank.value = Some(" ".to_owned());
    let raw = RawSnapshot {
        application: "calculator".to_owned(),
        elements: vec![display, sensitive, blank],
    };
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    assert_eq!(snapshot.dropped(), 2);
    assert_eq!(snapshot.elements().len(), 1);
    assert!(snapshot.render().contains("e1 text value=\"12\""));
}

#[test]
fn budget_drops_labels_before_interactive_elements() {
    let mut elements = Vec::new();
    for id in 0..6 {
        elements.push(element(id, &format!("label {id}"), &[]));
        elements.push(element(
            100 + id,
            &format!("button {id}"),
            &[Capability::Invoke],
        ));
    }
    let raw = RawSnapshot {
        application: "a".to_owned(),
        elements,
    };
    let budget = ObservationBudget {
        max_elements: 8,
        ..ObservationBudget::default()
    };
    let snapshot = Snapshot::build(SnapshotId(1), raw, budget);
    assert_eq!(snapshot.elements().len(), 8);
    assert_eq!(snapshot.dropped(), 4);
    let interactive = snapshot
        .elements()
        .iter()
        .filter(|element| !element.raw.capabilities.is_empty())
        .count();
    assert_eq!(interactive, 6);
}

#[test]
fn names_and_values_are_truncated() {
    let mut long = element(1, &"n".repeat(500), &[Capability::SetValue]);
    long.value = Some("v".repeat(500));
    let raw = RawSnapshot {
        application: "a".to_owned(),
        elements: vec![long],
    };
    let rendered = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default()).render();
    assert!(rendered.contains(&format!("\"{}\" ", "n".repeat(120))));
    assert!(rendered.contains(&format!("value=\"{}\"", "v".repeat(200))));
    assert!(!rendered.contains(&"n".repeat(121)));
}

#[test]
fn fingerprint_tracks_content_and_lookup_uses_handles() {
    let mut app = FakeApp::new();
    let first = Snapshot::build(
        SnapshotId(1),
        app.snapshot().unwrap(),
        ObservationBudget::default(),
    );
    let same = Snapshot::build(
        SnapshotId(2),
        app.snapshot().unwrap(),
        ObservationBudget::default(),
    );
    assert_eq!(first.fingerprint(), same.fingerprint());
    app.remember = true;
    let changed = Snapshot::build(
        SnapshotId(3),
        app.snapshot().unwrap(),
        ObservationBudget::default(),
    );
    assert_ne!(first.fingerprint(), changed.fingerprint());
    let search = first.element(ElementRef(4)).unwrap();
    assert_eq!(
        changed.find_by_handle(&search.raw.handle).unwrap().raw.name,
        "Search"
    );
    assert!(first.element(ElementRef(0)).is_none());
    assert!(first.element(ElementRef(99)).is_none());
}

#[test]
fn refs_and_snapshot_ids_parse_strictly() {
    assert_eq!(ElementRef::parse("e12"), Some(ElementRef(12)));
    for bad in ["e", "e0", "e01", "E1", "e-1", "e1 ", "12", "e99999999999"] {
        assert_eq!(ElementRef::parse(bad), None, "{bad}");
    }
    assert_eq!(SnapshotId::parse("s0"), Some(SnapshotId(0)));
    assert_eq!(SnapshotId::parse("s007"), None);
}

#[test]
fn contract_is_sent_once_in_the_system_field() {
    let snapshot = Snapshot::build(
        SnapshotId(1),
        FakeApp::new().snapshot().unwrap(),
        ObservationBudget::default(),
    );
    let request = compuse_agent::build_request("task", &[], &snapshot);
    assert_eq!(request.system, compuse_agent::PLANNER_CONTRACT);
    assert!(!request.text.contains("Reply with exactly one JSON object"));
    assert!(
        request
            .text
            .starts_with("task: \"task\"\nhistory: none\nobservation:\nsnapshot s1 ")
    );
    assert_eq!(
        request.byte_len(),
        request.system.len() + request.text.len()
    );
}

#[test]
fn element_selector_keeps_query_matches_with_original_refs_and_collapses_rest() {
    let mut elements: Vec<RawElement> = (0..150)
        .map(|id| element(id, &format!("Noise item {id}"), &[Capability::Invoke]))
        .collect();
    elements[120] = element(999, "Export Video Draft", &[Capability::Invoke]);
    let snapshot = Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "editor.exe".to_owned(),
            elements,
        },
        ObservationBudget::default(),
    );
    let mut selected = String::new();
    snapshot.render_selected_into("Click Export Video Draft", 20, &mut selected);
    assert!(selected.contains("shown 20"));
    assert!(selected.contains("e121 "));
    assert!(selected.contains("Export Video Draft"));
    assert!(selected.contains("elements omitted)"));
    assert!(selected.len() < snapshot.render().len() / 3);
}
