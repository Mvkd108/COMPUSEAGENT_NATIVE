use compuse_mcp::{Gate, RiskLevel, Tool, ToolPolicy, Validation, Verdict, validate};
use serde_json::{Value, json};

fn tool(server: &str, name: &str, annotations: Value) -> Tool {
    Tool::from_json(
        server,
        &json!({
            "name": name,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "minLength": 1 },
                    "count": { "type": "integer", "minimum": 0, "maximum": 10 },
                    "tags": { "type": "array", "items": { "enum": ["a", "b"] }, "maxItems": 2 }
                },
                "required": ["path"],
                "additionalProperties": false
            },
            "annotations": annotations
        }),
    )
    .unwrap()
}

#[test]
fn annotations_from_an_untrusted_server_cannot_lower_risk() {
    let read = tool(
        "web",
        "read_file",
        json!({ "readOnlyHint": true, "openWorldHint": false }),
    );
    let policy = ToolPolicy::default();
    let risk = policy.risk(&read);
    assert_eq!(risk.level, RiskLevel::Destructive);
    assert!(risk.open_world);
    assert!(matches!(
        Gate::new(&policy).check(&read, json!({ "path": "a.txt" })),
        Verdict::NeedsConfirmation(_)
    ));
}

#[test]
fn a_trusted_server_uses_spec_defaults_for_missing_annotations() {
    let mut policy = ToolPolicy::default();
    policy.trust_server("fs");
    let bare = tool("fs", "write", json!({}));
    let risk = policy.risk(&bare);
    assert_eq!(risk.level, RiskLevel::Destructive);
    assert!(risk.open_world);
    let additive = tool(
        "fs",
        "append",
        json!({ "destructiveHint": false, "openWorldHint": false }),
    );
    assert_eq!(policy.risk(&additive).level, RiskLevel::Write);
    let Verdict::NeedsConfirmation(pending) =
        Gate::new(&policy).check(&additive, json!({ "path": "log" }))
    else {
        panic!("writes are confirmed");
    };
    assert_eq!(pending.reason, "append changes data");
    let read = tool(
        "fs",
        "read",
        json!({ "readOnlyHint": true, "openWorldHint": false }),
    );
    assert!(matches!(
        Gate::new(&policy).check(&read, json!({ "path": "a" })),
        Verdict::Allowed(_)
    ));
}

#[test]
fn invalid_arguments_are_refused_and_denied_tools_never_run() {
    let mut policy = ToolPolicy::default();
    policy.mark_read_only("fs", "read");
    let read = tool("fs", "read", json!({}));
    let gate = Gate::new(&policy);
    for (arguments, reason) in [
        (json!({}), "arguments.path is required"),
        (json!({ "path": "" }), "arguments.path is too short"),
        (
            json!({ "path": "a", "count": 11 }),
            "arguments.count is above the maximum",
        ),
        (
            json!({ "path": "a", "count": 1.5 }),
            "arguments.count must be integer",
        ),
        (
            json!({ "path": "a", "tags": ["c"] }),
            "arguments.tags[0] is not one of the allowed values",
        ),
        (
            json!({ "path": "a", "extra": true }),
            "arguments.extra is not an allowed property",
        ),
        (json!("a"), "arguments must be object"),
    ] {
        assert_eq!(
            gate.check(&read, arguments),
            Verdict::Refused(reason.to_owned())
        );
    }
    assert!(matches!(
        gate.check(&read, json!({ "path": "a", "count": 3 })),
        Verdict::Allowed(_)
    ));
    policy.deny("fs", "read");
    assert!(matches!(
        Gate::new(&policy).check(&read, json!({ "path": "a" })),
        Verdict::Refused(_)
    ));
}

#[test]
fn schemas_the_validator_cannot_fully_check_need_a_human() {
    let schema = json!({
        "type": "object",
        "properties": { "q": { "type": "string", "pattern": "^[a-z]+$" } }
    });
    assert_eq!(
        validate(&schema, &json!({ "q": "abc" })),
        Validation::Unsupported("keyword pattern at arguments.q".to_owned())
    );
    let mut policy = ToolPolicy::default();
    policy.mark_read_only("s", "search");
    let search = Tool::from_json("s", &json!({ "name": "search", "inputSchema": schema })).unwrap();
    assert!(matches!(
        Gate::new(&policy).check(&search, json!({ "q": "abc" })),
        Verdict::NeedsConfirmation(_)
    ));
    assert!(matches!(
        validate(&json!({ "type": "string" }), &json!("x")),
        Validation::Invalid(_)
    ));
}

#[test]
fn tool_names_follow_the_spec() {
    for bad in ["", "has space", &"x".repeat(129), "semi;colon"] {
        assert!(
            Tool::from_json(
                "s",
                &json!({ "name": bad, "inputSchema": { "type": "object" } })
            )
            .is_err()
        );
    }
    assert!(
        Tool::from_json(
            "s",
            &json!({ "name": "get_file.v2-beta", "inputSchema": { "type": "object" } })
        )
        .is_ok()
    );
    assert!(Tool::from_json("s", &json!({ "name": "x" })).is_err());
}
