mod support;

use compuse_agent::{
    Capabilities, Capability, Command, ElementHandle, ElementRef, ElementStates, Engine,
    ObservationBudget, PlanRejection, Policy, RawElement, RawSnapshot, Role, RunLimits,
    SelectionBudget, Snapshot, SnapshotId, parse_plan, select_elements,
};
use support::{FakeApp, RecordingConfirmer, ScriptedPlanner};

fn element(id: u16, depth: u16, role: Role, name: &str, capabilities: &[Capability]) -> RawElement {
    RawElement {
        handle: ElementHandle::new(id.to_be_bytes().to_vec()),
        depth,
        role,
        name: name.to_owned(),
        value: None,
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(capabilities),
        bounds: Default::default(),
        automation_id: None,
    }
}

fn crowded() -> Snapshot {
    let mut elements = vec![
        element(1, 0, Role::Window, "Todo", &[]),
        element(2, 1, Role::Edit, "New todo", &[Capability::SetValue]),
        element(3, 1, Role::List, "Items", &[]),
    ];
    for index in 0..150u16 {
        let name = if index == 97 {
            "Done: Renew passport".to_owned()
        } else {
            format!("Done: Errand number {index}")
        };
        elements.push(element(
            10 + index,
            2,
            Role::CheckBox,
            &name,
            &[Capability::Toggle],
        ));
    }
    Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "todo.exe".to_owned(),
            elements,
        },
        ObservationBudget::default(),
    )
}

fn reference_of(snapshot: &Snapshot, name: &str) -> ElementRef {
    snapshot
        .elements()
        .iter()
        .find(|element| element.raw.name == name)
        .unwrap()
        .reference
}

#[test]
fn the_task_target_and_its_ancestors_are_kept_within_budget() {
    let snapshot = crowded();
    let budget = SelectionBudget::default();
    let keep = select_elements(&snapshot, "Mark \"Renew passport\" as done.", &[], budget).unwrap();
    let kept = keep.iter().filter(|kept| **kept).count();
    assert!(kept <= budget.max_elements + 2, "{kept}");
    let index = |name: &str| {
        snapshot
            .elements()
            .iter()
            .position(|element| element.raw.name == name)
            .unwrap()
    };
    assert!(keep[index("Done: Renew passport")]);
    assert!(keep[index("Items")]);
    assert!(keep[index("Todo")]);
    let mut rendered = String::new();
    snapshot.render_selected_into(&keep, &mut rendered);
    assert!(rendered.contains("\"Done: Renew passport\""));
    assert!(rendered.contains(" hidden\n"));
    assert!(
        rendered.len() * 2 < snapshot.render().len(),
        "{}",
        rendered.len()
    );
}

#[test]
fn small_screens_are_never_trimmed() {
    let snapshot = crowded();
    let budget = SelectionBudget {
        max_elements: 60,
        min_elements_to_select: 1000,
    };
    assert!(select_elements(&snapshot, "anything", &[], budget).is_none());
}

#[test]
fn recently_used_elements_stay_visible() {
    let snapshot = crowded();
    let recent = reference_of(&snapshot, "Done: Errand number 3");
    let keep = select_elements(
        &snapshot,
        "unrelated words",
        &[recent],
        SelectionBudget::default(),
    )
    .unwrap();
    let position = snapshot
        .elements()
        .iter()
        .position(|element| element.reference == recent)
        .unwrap();
    assert!(keep[position]);
}

#[test]
fn show_is_validated_like_any_other_action() {
    let snapshot = crowded();
    let policy = Policy::new(["todo.exe"]);
    let ok = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"show","ref":"e40"}]}"#,
        &snapshot,
        &policy,
    )
    .unwrap();
    assert_eq!(ok.actions[0].command, Command::Show);
    assert_eq!(
        parse_plan(
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"show","ref":"e9999"}]}"#,
            &snapshot,
            &policy,
        )
        .unwrap_err(),
        PlanRejection::UnknownRef { index: 0 }
    );
    assert_eq!(
        parse_plan(
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"show","ref":"e4","text":"x"}]}"#,
            &snapshot,
            &policy,
        )
        .unwrap_err(),
        PlanRejection::Malformed
    );
}

#[test]
fn show_reveals_everything_next_step_without_touching_the_app() {
    let budget = SelectionBudget {
        max_elements: 2,
        min_elements_to_select: 0,
    };
    let mut engine = Engine::new(
        FakeApp::new(),
        ScriptedPlanner::new(&[
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"show","ref":"e3"}]}"#,
            r#"{"snapshot":"s1","status":"give_up","actions":[]}"#,
        ]),
        RecordingConfirmer::answering(false),
        Policy::new(["notes.exe"]),
        RunLimits::default(),
    )
    .with_element_selection(budget);
    engine.run("search notes for rust");
    let (app, planner, _) = engine.into_parts();
    let requests = planner.requests;
    assert_eq!(requests.len(), 2, "{requests:#?}");
    assert!(requests[0].contains(" hidden\n"), "{}", requests[0]);
    assert!(!requests[1].contains(" hidden\n"), "{}", requests[1]);
    assert!(
        requests[1].contains("step 1: show s1/e3"),
        "{}",
        requests[1]
    );
    assert!(app.performed.is_empty());
}

#[test]
fn the_element_after_a_matched_label_is_kept_with_it() {
    let mut elements = vec![
        element(1, 0, Role::Window, "Expenses", &[]),
        element(2, 1, Role::Table, "Sheet1", &[]),
    ];
    for row in 0..60u16 {
        let label = if row == 46 {
            "Train to Porto".to_owned()
        } else {
            format!("Expense {row}")
        };
        let mut name_cell = element(
            100 + 2 * row,
            2,
            Role::Cell,
            &format!("A{row}"),
            &[Capability::SetValue],
        );
        name_cell.value = Some(label);
        let mut amount = element(
            101 + 2 * row,
            2,
            Role::Cell,
            &format!("B{row}"),
            &[Capability::SetValue],
        );
        amount.value = Some("12".to_owned());
        elements.push(name_cell);
        elements.push(amount);
    }
    let snapshot = Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "sheet.exe".to_owned(),
            elements,
        },
        ObservationBudget::default(),
    );
    let keep = select_elements(
        &snapshot,
        "change the amount for Train to Porto to 45",
        &[],
        SelectionBudget::default(),
    )
    .unwrap();
    let kept = |name: &str| {
        snapshot
            .elements()
            .iter()
            .zip(&keep)
            .any(|(element, kept)| *kept && element.raw.name == name)
    };
    assert!(kept("A46"));
    assert!(kept("B46"));
    assert!(!kept("B50"));
}
