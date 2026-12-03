use std::process::Command;
use std::time::Duration;

use compuse_agent::{Risk, ToolCheck, ToolHost};
use compuse_mcp::{Client, Implementation, McpToolHost, Stdio, ToolPolicy};

fn host(policy: ToolPolicy) -> McpToolHost<Stdio> {
    let transport = Stdio::spawn(&mut Command::new(env!(
        "CARGO_BIN_EXE_compuse-mcp-demo-server"
    )))
    .unwrap();
    let client = Client::connect(
        transport,
        "demo",
        Implementation {
            name: "compuse".to_owned(),
            version: "0".to_owned(),
        },
        Duration::from_secs(10),
    )
    .unwrap();
    McpToolHost::new(vec![client], policy).unwrap()
}

#[test]
fn mcp_tools_become_agent_tools_behind_the_gate() {
    let mut policy = ToolPolicy::default();
    policy.trust_server("demo");
    let mut host = host(policy);
    let catalog = host.catalog();
    let names: Vec<&str> = catalog.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, ["demo.echo", "demo.add", "demo.delete_note"]);
    assert_eq!(catalog[1].arguments, "a:number, b:number");
    assert_eq!(catalog[0].arguments, "text:string");

    assert_eq!(
        host.check("demo.add", r#"{"a":1,"b":2}"#),
        ToolCheck::Allowed
    );
    assert_eq!(
        host.call("demo.add", r#"{"a":1,"b":2}"#, false).unwrap(),
        "3\n{\"sum\":3.0}"
    );
    assert!(matches!(
        host.check("demo.delete_note", r#"{"id":1}"#),
        ToolCheck::NeedsConfirmation {
            risk: Risk::Destructive,
            ..
        }
    ));
    assert!(host.call("demo.delete_note", r#"{"id":1}"#, false).is_err());
    let confirmed = host.call("demo.delete_note", r#"{"id":1}"#, true);
    assert_eq!(
        confirmed,
        Err("the tool reported an error: no such note".to_owned())
    );
    assert!(matches!(
        host.check("demo.add", r#"{"a":"x","b":2}"#),
        ToolCheck::Refused(_)
    ));
    assert!(matches!(
        host.check("demo.nope", "{}"),
        ToolCheck::Refused(_)
    ));
}

#[test]
fn compact_catalog_is_smaller_than_full_schemas() {
    let host = host(ToolPolicy::default());
    let compact: usize = host
        .catalog()
        .iter()
        .map(|tool| tool.name.len() + tool.arguments.len() + tool.summary.len() + 24)
        .sum();
    let transport = Stdio::spawn(&mut Command::new(env!(
        "CARGO_BIN_EXE_compuse-mcp-demo-server"
    )))
    .unwrap();
    let mut client = Client::connect(
        transport,
        "demo",
        Implementation {
            name: "compuse".to_owned(),
            version: "0".to_owned(),
        },
        Duration::from_secs(10),
    )
    .unwrap();
    let full: usize = client
        .list_tools()
        .unwrap()
        .iter()
        .map(|tool| {
            serde_json::json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.input_schema,
            })
            .to_string()
            .len()
        })
        .sum();
    println!("catalog bytes: compact {compact}, full schemas {full}");
    assert!(compact * 2 < full, "compact {compact} full {full}");
}
