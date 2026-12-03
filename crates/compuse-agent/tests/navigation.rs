use compuse_agent::{
    Capabilities, Capability, Command, ElementHandle, ElementStates, ObservationBudget,
    PlanRejection, Policy, RawElement, RawSnapshot, Role, Snapshot, SnapshotId, parse_plan,
    site_of,
};

#[test]
fn sites_are_parsed_by_the_url_standard() {
    let cases = [
        ("https://Shop.Example/pricing?x=1", Some("web:shop.example")),
        ("https://shop.example:8443/", Some("web:shop.example:8443")),
        ("https://shop.example:443/", Some("web:shop.example")),
        ("http://localhost:3000/app", Some("web:localhost:3000")),
        ("http://127.0.0.1:9000", Some("web:127.0.0.1:9000")),
        ("https://bücher.example/", Some("web:xn--bcher-kva.example")),
        ("http://shop.example/", None),
        ("https://user:pass@shop.example/", None),
        ("https://user@shop.example/", None),
        ("javascript:alert(1)", None),
        ("data:text/html,hi", None),
        ("file:///etc/passwd", None),
        ("shop.example", None),
        ("", None),
    ];
    for (url, site) in cases {
        assert_eq!(site_of(url).as_deref(), site, "{url}");
    }
    let long = format!("https://shop.example/{}", "a".repeat(2100));
    assert_eq!(site_of(&long), None);
}

fn page() -> Snapshot {
    let document = RawElement {
        handle: ElementHandle::new(vec![1]),
        depth: 0,
        role: Role::Document,
        name: "Shop".to_owned(),
        value: None,
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(&[Capability::Navigate, Capability::Scroll]),
        bounds: Default::default(),
        automation_id: None,
    };
    let button = RawElement {
        handle: ElementHandle::new(vec![2]),
        role: Role::Button,
        name: "Buy".to_owned(),
        capabilities: Capabilities::of(&[Capability::Invoke]),
        ..document.clone()
    };
    Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "web:shop.example".to_owned(),
            elements: vec![document, button],
        },
        ObservationBudget::default(),
    )
}

fn navigate(reference: &str, url: &str) -> String {
    format!(
        r#"{{"snapshot":"s1","status":"continue","actions":[{{"do":"navigate","ref":"{reference}","url":"{url}"}}]}}"#
    )
}

#[test]
fn navigation_is_limited_to_allowlisted_sites_on_documents() {
    let policy = Policy::new(["web:shop.example", "web:docs.example"]);
    let plan = parse_plan(
        &navigate("e1", "https://docs.example/start"),
        &page(),
        &policy,
    )
    .unwrap();
    assert_eq!(
        plan.actions[0].command,
        Command::Navigate("https://docs.example/start".to_owned())
    );
    assert_eq!(
        parse_plan(
            &navigate("e1", "https://evil.example/collect?data=secret"),
            &page(),
            &policy
        )
        .unwrap_err(),
        PlanRejection::DisallowedSite { index: 0 }
    );
    assert_eq!(
        parse_plan(&navigate("e1", "javascript:alert(1)"), &page(), &policy).unwrap_err(),
        PlanRejection::InvalidUrl { index: 0 }
    );
    assert_eq!(
        parse_plan(&navigate("e2", "https://docs.example/"), &page(), &policy).unwrap_err(),
        PlanRejection::Unsupported { index: 0 }
    );
    let stray_url = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e2","url":"https://docs.example/"}]}"#;
    assert_eq!(
        parse_plan(stray_url, &page(), &policy).unwrap_err(),
        PlanRejection::Malformed
    );
    let missing =
        r#"{"snapshot":"s1","status":"continue","actions":[{"do":"navigate","ref":"e1"}]}"#;
    assert_eq!(
        parse_plan(missing, &page(), &policy).unwrap_err(),
        PlanRejection::Malformed
    );
}
