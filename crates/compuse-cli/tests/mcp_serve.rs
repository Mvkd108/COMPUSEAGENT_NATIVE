use std::process::Command;
use std::time::Duration;

use compuse_companion::{
    AttentionPolicy, Author, Clock, Companion, Observation, SourceKind, WorldStore,
};
use compuse_mcp::{Client, Gate, Implementation, Stdio, ToolPolicy, Verdict};
use serde_json::json;

#[test]
fn compuse_mcp_serve_answers_real_stdio_mcp_client() {
    let dir = std::env::temp_dir().join(format!("compuse-mcp-serve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let world_path = dir.join("world.json");

    let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
    companion.observe(&Observation::new(
        1_796_029_200_000,
        SourceKind::Screen,
        "Slack",
        "dm-priya",
        Author::Other("Priya".to_owned()),
        "Could you review my PR before tomorrow noon?",
    ));
    WorldStore::new(&world_path)
        .save(companion.world())
        .unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_compuse"));
    command
        .env("COMPUSE_HOME", &dir)
        .arg("mcp")
        .arg("serve")
        .arg("--world")
        .arg(&world_path);

    let transport = Stdio::spawn(&mut command).unwrap();
    let mut client = Client::connect(
        transport,
        "compuse",
        Implementation {
            name: "test-client".to_owned(),
            version: "0.1.0".to_owned(),
        },
        Duration::from_secs(10),
    )
    .unwrap();

    let tools = client.list_tools().unwrap();
    assert_eq!(tools.len(), 3);

    let mut policy = ToolPolicy::default();
    policy.trust_server("compuse");
    let gate = Gate::new(&policy);

    let call = |client: &mut Client<Stdio>, name: &str, args: serde_json::Value| {
        let tool = tools.iter().find(|tool| tool.name == name).unwrap();
        let Verdict::Allowed(approved) = gate.check(tool, args) else {
            panic!("{name} should be allowed as read-only");
        };
        client.call_tool(&approved).unwrap()
    };

    let recall = call(
        &mut client,
        "compuse_recall",
        json!({ "query": "review PR" }),
    );
    assert!(!recall.is_error);
    assert!(
        recall
            .content
            .iter()
            .any(|text| text.contains("review my PR"))
    );

    let items = call(
        &mut client,
        "compuse_items",
        json!({ "include_closed": true }),
    );
    assert!(!items.is_error);
    assert!(items.content.iter().any(|text| text.contains("Priya")));

    let sessions = call(&mut client, "compuse_sessions", json!({}));
    assert!(!sessions.is_error);

    let _ = std::fs::remove_dir_all(&dir);
}
