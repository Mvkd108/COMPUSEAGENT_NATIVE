mod support;

use compuse_agent::{
    Backend, Command, ObservationBudget, PlanRejection, PlanStatus, Policy, Role, Snapshot,
    SnapshotId, is_credential_field, is_payment_card_field, parse_plan,
};
use support::FakeApp;

fn snapshot() -> Snapshot {
    Snapshot::build(
        SnapshotId(1),
        FakeApp::new().snapshot().unwrap(),
        ObservationBudget::default(),
    )
}

fn parse(reply: &str) -> Result<compuse_agent::ValidatedPlan, PlanRejection> {
    parse_plan(reply, &snapshot(), &Policy::new(["notes.exe"]))
}

#[test]
fn valid_plans_parse() {
    let plan = parse(r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"a\nb"},{"do":"key","keys":"Enter"},{"do":"focus","ref":"e2"}]}"#).unwrap();
    assert_eq!(plan.status, PlanStatus::Continue);
    assert_eq!(plan.actions.len(), 3);
    assert!(matches!(plan.actions[0].command, Command::SetValue(ref text) if text == "a\nb"));
    assert!(plan.actions[1].target.is_none());
    assert_eq!(
        parse(" {\"snapshot\":\"s1\",\"status\":\"done\",\"actions\":[]} \n")
            .unwrap()
            .status,
        PlanStatus::Done
    );
}

#[test]
fn structural_violations_are_malformed() {
    let cases = [
        "",
        "not json",
        r#"{"snapshot":"s1","status":"done","actions":[]} trailing"#,
        r#"{"snapshot":"s1","status":"done","actions":[],"risk":"none"}"#,
        r#"{"snapshot":"s1","snapshot":"s1","status":"done","actions":[]}"#,
        r#"{"snapshot":"s1","status":"finished","actions":[]}"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"click","ref":"e4"}]}"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e4","x":10}]}"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e4","text":"x"}]}"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2"}]}"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"scroll","ref":"e2"}]}"#,
        r#"[{"snapshot":"s1","status":"done","actions":[]}]"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"click_point","x":711,278}]}"#,
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"click_point","x":254,y":318}]}"#,
    ];
    for reply in cases {
        assert_eq!(
            parse(reply).unwrap_err(),
            PlanRejection::Malformed,
            "{reply}"
        );
    }
}

#[test]
fn semantic_violations_are_specific() {
    let long_text = format!(
        r#"{{"snapshot":"s1","status":"continue","actions":[{{"do":"set_value","ref":"e2","text":"{}"}}]}}"#,
        "a".repeat(4097)
    );
    let huge = format!(
        r#"{{"snapshot":"s1","status":"done","actions":[],"pad":"{}"}}"#,
        "a".repeat(17 * 1024)
    );
    let cases = [
        (
            r#"{"snapshot":"s2","status":"done","actions":[]}"#,
            PlanRejection::WrongSnapshot,
        ),
        (
            r#"{"snapshot":"s01","status":"done","actions":[]}"#,
            PlanRejection::WrongSnapshot,
        ),
        (
            r#"{"snapshot":"s1","status":"done","actions":[{"do":"focus","ref":"e2"}]}"#,
            PlanRejection::ActionCount,
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[]}"#,
            PlanRejection::ActionCount,
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"},{"do":"focus","ref":"e2"}]}"#,
            PlanRejection::ActionCount,
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e99"}]}"#,
            PlanRejection::UnknownRef { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e0"}]}"#,
            PlanRejection::UnknownRef { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"@s1:e4"}]}"#,
            PlanRejection::UnknownRef { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke"}]}"#,
            PlanRejection::MissingRef { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"focus","ref":"e2"},{"do":"key","ref":"e2","keys":"a"}]}"#,
            PlanRejection::UnexpectedRef { index: 1 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"toggle","ref":"e4"}]}"#,
            PlanRejection::Unsupported { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"scroll","ref":"e2","direction":"down"}]}"#,
            PlanRejection::Unsupported { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e7"}]}"#,
            PlanRejection::Disabled { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e6","text":"x"}]}"#,
            PlanRejection::PasswordTarget { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":""}]}"#,
            PlanRejection::InvalidText { index: 0 },
        ),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"a\u0007"}]}"#,
            PlanRejection::InvalidText { index: 0 },
        ),
        (long_text.as_str(), PlanRejection::InvalidText { index: 0 }),
        (
            r#"{"snapshot":"s1","status":"continue","actions":[{"do":"key","keys":"ctrl+ctrl+a"}]}"#,
            PlanRejection::InvalidKeys { index: 0 },
        ),
        (huge.as_str(), PlanRejection::TooLarge),
    ];
    for (reply, expected) in cases {
        assert_eq!(parse(reply).unwrap_err(), expected, "{reply:.120}");
    }
}

#[test]
fn focusing_a_password_field_is_allowed() {
    let plan =
        parse(r#"{"snapshot":"s1","status":"continue","actions":[{"do":"focus","ref":"e6"}]}"#)
            .unwrap();
    assert_eq!(plan.actions[0].command, Command::Focus);
}

#[test]
fn payment_card_fields_reject_writes_but_allow_focus() {
    let mut raw = FakeApp::new().snapshot().unwrap();
    raw.elements[1].name = "Card Number".to_owned();
    let snap = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    let policy = Policy::new(["notes.exe"]);
    let write = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"4111"}]}"#,
        &snap,
        &policy,
    );
    assert_eq!(
        write.unwrap_err(),
        PlanRejection::PaymentCardTarget { index: 0 }
    );
    let focus = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"focus","ref":"e2"}]}"#,
        &snap,
        &policy,
    );
    assert_eq!(focus.unwrap().actions[0].command, Command::Focus);
}

#[test]
fn sensitive_labels_depend_on_role_and_whole_tokens() {
    for (role, label, payment, credential) in [
        (Role::Text, "License expiration date", false, false),
        (Role::Text, "Subscription expiry", false, false),
        (Role::Text, "Expiration", false, false),
        (Role::Edit, "Expiration date", true, false),
        (Role::Edit, "Card No.", true, false),
        (Role::Edit, "Card #", true, false),
        (Role::Edit, "Card#", true, false),
        (Role::Edit, "Card num", true, false),
        (Role::Edit, "Card no", true, false),
        (Role::Edit, "Credit Card No.", true, false),
        (Role::Edit, "Debit Card #", true, false),
        (Role::Edit, "Gift Card num", true, false),
        (Role::Edit, "Visitor Card No.", true, false),
        (Role::Edit, "Credit Membership Card #", true, false),
        (Role::Edit, "Membership Card No.", false, false),
        (Role::Edit, "Member Card #", false, false),
        (Role::Edit, "Loyalty Card num", false, false),
        (Role::Edit, "Rewards Card no", false, false),
        (Role::Edit, "Library Card#", false, false),
        (Role::Edit, "Student Card No.", false, false),
        (Role::Edit, "Insurance Card #", false, false),
        (Role::Edit, "SIM Card No.", false, false),
        (Role::Edit, "ID Card #", false, false),
        (Role::Edit, "License No.", false, false),
        (Role::Edit, "Tracking #", false, false),
        (Role::Edit, "Card notes", false, false),
        (Role::Edit, "CVC2", true, false),
        (Role::Edit, "CVV2", true, false),
        (Role::Edit, "Card expiry", true, false),
        (Role::Edit, "Billing expiration date", true, false),
        (Role::Edit, "Billing Date (M/D/Y)", false, false),
        (Role::Edit, "Payment Date (MM/DD/YYYY)", false, false),
        (Role::Edit, "Billing Date (MM/YYYY)", false, false),
        (Role::Edit, "Payment Date (M/YY)", false, false),
        (Role::Edit, "Billing Exp. Date (M/D/Y)", true, false),
        (Role::Edit, "Billing Address Line 1", false, false),
        (Role::Edit, "Billing Address Line 2", false, false),
        (Role::Edit, "Billing ZIP 90210", false, false),
        (Role::Edit, "Debit expiry", true, false),
        (Role::Edit, "EXP date", true, false),
        (Role::Edit, "Exp. MM/YY", true, false),
        (Role::Edit, "Exp. M/YY", true, false),
        (Role::Edit, "Exp Month", true, false),
        (Role::Edit, "Expiry Year", true, false),
        (Role::Edit, "License Exp Month", false, false),
        (Role::Edit, "Expiration date (MM/YYYY)", true, false),
        (Role::Edit, "Expiry YYYY / MM / DD", true, false),
        (Role::Edit, "Exp. M/D/Y", true, false),
        (Role::Edit, "Valid thru (M/D/Y)", true, false),
        (Role::Edit, "Expiration date (12/2027)", true, false),
        (Role::Edit, "Expiry 202712", true, false),
        (Role::Edit, "DD/MM/YYYY", false, false),
        (Role::Edit, "Date (DD/MM/YYYY)", false, false),
        (Role::Edit, "YY/MM", false, false),
        (Role::Edit, "Valid thru (MM/YYYY)", true, false),
        (Role::Edit, "Good thru", true, false),
        (Role::Edit, "Valid Until (DD/MM/YYYY)", true, false),
        (
            Role::Edit,
            "Gift Card Valid Until (DD/MM/YYYY)",
            true,
            false,
        ),
        (Role::Edit, "Valid through (DD/MM/YYYY)", true, false),
        (Role::Edit, "Good through (DD/MM/YYYY)", true, false),
        (Role::Edit, "Use by (DD/MM/YYYY)", true, false),
        (Role::Edit, "Expires (DD/MM/YYYY)", true, false),
        (Role::Edit, "Expires on (DD/MM/YYYY)", true, false),
        (Role::Edit, "Valid (DD/MM/YYYY)", false, false),
        (Role::Edit, "Until (DD/MM/YYYY)", false, false),
        (Role::Edit, "Invalid until (DD/MM/YYYY)", false, false),
        (
            Role::Edit,
            "Passport valid until (DD/MM/YYYY)",
            false,
            false,
        ),
        (
            Role::Edit,
            "Membership Card expires on (DD/MM/YYYY)",
            false,
            false,
        ),
        (Role::Text, "Valid Until (DD/MM/YYYY)", false, false),
        (Role::Edit, "Passport valid thru (DD/MM/YYYY)", false, false),
        (Role::Edit, "Card MM/YYYY", true, false),
        (Role::Edit, "Card Date (M/D/Y)", false, false),
        (Role::Edit, "Card Date (DD/MM/YYYY)", false, false),
        (Role::Edit, "Card Expiry (DD/MM/YYYY)", true, false),
        (Role::Edit, "Visa MM/YYYY", true, false),
        (Role::Edit, "Card Month", true, false),
        (Role::ComboBox, "Card Year", true, false),
        (Role::Edit, "Membership Card Month", false, false),
        (Role::Edit, "Library Card Year", false, false),
        (Role::Edit, "Credit Membership Card Year", true, false),
        (Role::Edit, "Membership Card M/YY", false, false),
        (Role::Edit, "Month", false, false),
        (Role::Edit, "Gift card 12/2027", false, false),
        (Role::Edit, "Gift card MM/YYYY", true, false),
        (
            Role::Edit,
            "License expiration date (MM/YYYY)",
            false,
            false,
        ),
        (Role::Edit, "Warranty expiry 202712", false, false),
        (Role::Edit, "Expiry month/year", true, false),
        (Role::Edit, "Card expiration date", true, false),
        (Role::Edit, "License expiration date", false, false),
        (Role::Edit, "Passport expiry", false, false),
        (Role::Edit, "Subscription exp date", false, false),
        (Role::Edit, "Domain Exp. MM/YY", false, false),
        (Role::Edit, "Certificate expiration date", false, false),
        (Role::Edit, "Warranty expiry month/year", false, false),
        (Role::Edit, "Membership expiration date", false, false),
        (Role::Edit, "MM/YY", true, false),
        (Role::Edit, "MM/YYYY", true, false),
        (Role::Edit, "MM / YY", true, false),
        (Role::Edit, "MM / YYYY", true, false),
        (Role::Edit, "M/YY", true, false),
        (Role::Edit, "M/YYYY", true, false),
        (Role::Edit, "M / Y", true, false),
        (Role::Edit, "DD/M/Y", false, false),
        (Role::Edit, "License MM/YY", false, false),
        (Role::Edit, "Account PIN", false, true),
        (Role::Edit, "Shipping address", false, false),
        (Role::Edit, "Password", false, true),
        (Role::Edit, "Passcode", false, true),
        (Role::Edit, "One-time code", false, true),
        (Role::ComboBox, "Security code", true, false),
        (Role::Text, "Visa •••• 4242", true, false),
        (Role::Text, "Card number 4111 1111 1111 1111", true, false),
        (Role::Text, "4111-1111-1111-1111", true, false),
        (Role::Text, "4111-1111-1111-1112", false, false),
        (Role::Text, "12/29", false, false),
        (Role::Text, "Card Month", false, false),
        (Role::Text, "Debit card 12/29", true, false),
        (Role::Text, "** code 4242", false, false),
        (Role::Text, "Pin message", false, false),
        (Role::Window, "SD Card", false, false),
        (Role::Window, "Card number", false, false),
        (Role::Button, "Add card", false, false),
        (Role::Button, "Pin message", false, false),
        (Role::MenuItem, "Pin message", false, false),
        (Role::Link, "Reset password", false, false),
    ] {
        assert_eq!(
            is_payment_card_field(role, label),
            payment,
            "{role:?}: {label}"
        );
        assert_eq!(
            is_credential_field(role, label),
            credential,
            "{role:?}: {label}"
        );
    }
}

#[test]
fn hybrid_vision_coordinates_and_allowlisted_app_switch_validate_strictly() {
    let raw = FakeApp::new().snapshot().unwrap();
    let snap = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    let policy = Policy::new(["notes.exe", "notepad.exe"]);

    let ok_click = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"click_point","x":500,"y":250}]}"#,
        &snap,
        &policy,
    )
    .unwrap();
    assert_eq!(
        ok_click.actions[0].command,
        Command::ClickPoint { x: 500, y: 250 }
    );

    let bad_coord = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"click_point","x":1001,"y":10}]}"#,
        &snap,
        &policy,
    );
    assert_eq!(
        bad_coord.unwrap_err(),
        PlanRejection::InvalidCoordinates { index: 0 }
    );

    let ok_drag = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"drag","from_x":100,"from_y":200,"to_x":800,"to_y":200}]}"#,
        &snap,
        &policy,
    )
    .unwrap();
    assert_eq!(
        ok_drag.actions[0].command,
        Command::Drag {
            from_x: 100,
            from_y: 200,
            to_x: 800,
            to_y: 200,
        }
    );

    let ok_switch = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"switch_app","app":"notepad.exe"}]}"#,
        &snap,
        &policy,
    )
    .unwrap();
    assert_eq!(
        ok_switch.actions[0].command,
        Command::SwitchApp("notepad.exe".to_owned())
    );

    let denied_switch = parse_plan(
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"switch_app","app":"powershell.exe"}]}"#,
        &snap,
        &policy,
    );
    assert_eq!(
        denied_switch.unwrap_err(),
        PlanRejection::DisallowedApp { index: 0 }
    );
}
