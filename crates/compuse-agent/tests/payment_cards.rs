use compuse_agent::{
    Capabilities, Capability, ElementHandle, ElementStates, ObservationBudget, PlanRejection,
    Policy, RawElement, RawSnapshot, Role, Snapshot, SnapshotId, parse_plan,
};

fn field(id: u8, name: &str, automation_id: Option<&str>, value: Option<&str>) -> RawElement {
    RawElement {
        handle: ElementHandle::new(vec![id]),
        depth: 1,
        role: Role::Edit,
        name: name.to_owned(),
        value: value.map(str::to_owned),
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(&[Capability::Focus, Capability::SetValue]),
        bounds: Default::default(),
        automation_id: automation_id.map(str::to_owned),
    }
}

fn checkout() -> Snapshot {
    Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "web:shop.example".to_owned(),
            elements: vec![
                field(1, "Email", None, Some("someone@example.com")),
                field(2, "Card number", None, Some("4242 4242 4242 4242")),
                field(3, "CVC", None, None),
                field(4, "Expiry (MM / YY)", None, None),
                field(5, "", Some("cc-number"), Some("4242")),
                field(6, "Discount code", None, None),
                field(7, "Security code", None, None),
            ],
        },
        ObservationBudget::default(),
    )
}

#[test]
fn card_fields_are_recognised_by_name_and_autocomplete() {
    let card = |name: &str, automation: Option<&str>| field(1, name, automation, None).is_secret();
    assert!(card("Card number", None));
    assert!(card("credit-card", None));
    assert!(card("CVV", None));
    assert!(card("Expiration date", None));
    assert!(card("", Some("cc-exp")));
    assert!(!card("Email", None));
    assert!(!card("Discount code", None));
    assert!(!card("Cardiology notes", None));
    let mut label = field(1, "Card number", None, None);
    label.role = Role::Text;
    label.capabilities = Capabilities::of(&[]);
    assert!(!label.is_secret());
}

#[test]
fn card_values_are_never_rendered() {
    let rendered = checkout().render();
    assert!(!rendered.contains("4242"), "{rendered}");
    assert!(rendered.contains("someone@example.com"));
    assert!(rendered.contains("Discount code"));
}

#[test]
fn typing_into_card_fields_is_refused() {
    let policy = Policy::new(["web:shop.example"]);
    for reference in ["e2", "e3", "e4", "e5", "e7"] {
        let reply = format!(
            r#"{{"snapshot":"s1","status":"continue","actions":[{{"do":"set_value","ref":"{reference}","text":"4242"}}]}}"#
        );
        assert_eq!(
            parse_plan(&reply, &checkout(), &policy).unwrap_err(),
            PlanRejection::PasswordTarget { index: 0 },
            "{reference}"
        );
    }
    let allowed = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e6","text":"SPRING"}]}"#;
    assert!(parse_plan(allowed, &checkout(), &policy).is_ok());
}
