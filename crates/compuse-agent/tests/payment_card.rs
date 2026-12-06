use compuse_agent::{
    Capabilities, Capability, ElementHandle, ElementStates, ObservationBudget, PlanRejection,
    Policy, RawElement, RawSnapshot, Role, Snapshot, SnapshotId, parse_plan,
};

fn field(id: u8, name: &str, automation_id: Option<&str>, focused: bool) -> RawElement {
    RawElement {
        handle: ElementHandle::new([id]),
        depth: 1,
        role: Role::Edit,
        name: name.to_owned(),
        value: Some("4111111111111111".to_owned()),
        is_password: false,
        states: ElementStates {
            enabled: true,
            focused,
            ..ElementStates::default()
        },
        capabilities: Capabilities::of(&[Capability::SetValue, Capability::Focus]),
        bounds: Default::default(),
        automation_id: automation_id.map(str::to_owned),
    }
}

fn checkout(focused_card: bool) -> Snapshot {
    Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "shop.example".to_owned(),
            elements: vec![
                field(1, "Card number", None, focused_card),
                field(2, "", Some("cc-csc"), false),
                field(3, "Expiry (MM/YY)", None, false),
                field(4, "Email", None, !focused_card),
            ],
        },
        ObservationBudget::default(),
    )
}

fn parse(snapshot: &Snapshot, action: &str) -> Result<compuse_agent::ValidatedPlan, PlanRejection> {
    let reply = format!(r#"{{"snapshot":"s1","status":"continue","actions":[{action}]}}"#);
    parse_plan(&reply, snapshot, &Policy::new(["shop.example"]))
}

#[test]
fn card_fields_are_recognised_by_label_and_by_autofill_token() {
    let names = [
        ("Card number", None, true),
        ("CVC", None, true),
        ("Security code", None, true),
        ("Expiration date", None, true),
        ("MM / YY", None, true),
        ("", Some("cc-number"), true),
        ("", Some("billing cc-exp-month"), true),
        ("Email", None, false),
        ("Discount code", None, false),
        ("Name on card", None, false),
        ("Order number", None, false),
    ];
    for (name, id, card) in names {
        assert_eq!(
            field(0, name, id, false).is_payment_card(),
            card,
            "{name} {id:?}"
        );
    }
}

#[test]
fn card_values_never_reach_the_model() {
    let snapshot = checkout(false);
    let text = snapshot.render();
    for line in text.lines().filter(|line| line.contains(" card ")) {
        assert!(!line.contains("4111"), "{text}");
    }
    assert_eq!(text.matches(" card ").count(), 3, "{text}");
    assert!(text.contains(r#"card "cc-csc""#), "{text}");
    assert!(text.contains(r#"card "Card number""#), "{text}");
    assert!(snapshot.elements()[3].raw.value.is_some());
}

#[test]
fn typing_into_card_fields_is_refused() {
    let snapshot = checkout(false);
    for reference in ["e1", "e2", "e3"] {
        let action = format!(r#"{{"do":"set_value","ref":"{reference}","text":"4242"}}"#);
        assert_eq!(
            parse(&snapshot, &action).unwrap_err(),
            PlanRejection::PaymentCardTarget { index: 0 }
        );
    }
    assert!(parse(&snapshot, r#"{"do":"focus","ref":"e1"}"#).is_ok());
    assert!(
        parse(
            &snapshot,
            r#"{"do":"set_value","ref":"e4","text":"a@b.example"}"#
        )
        .is_ok()
    );
}

#[test]
fn keystrokes_into_a_focused_card_field_are_refused() {
    let focused = checkout(true);
    assert_eq!(
        parse(&focused, r#"{"do":"key","keys":"4"}"#).unwrap_err(),
        PlanRejection::TypingIntoSealedField { index: 0 }
    );
    assert!(parse(&focused, r#"{"do":"key","keys":"tab"}"#).is_ok());
    assert!(parse(&checkout(false), r#"{"do":"key","keys":"4"}"#).is_ok());
}
