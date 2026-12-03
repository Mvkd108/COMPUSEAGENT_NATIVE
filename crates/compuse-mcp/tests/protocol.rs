use std::collections::VecDeque;
use std::time::Duration;

use compuse_mcp::{Client, Implementation, McpError, Negotiated, Transport};
use serde_json::{Value, json};

#[derive(Default)]
struct Scripted {
    replies: VecDeque<Value>,
    sent: Vec<Value>,
}

impl Transport for Scripted {
    fn send(&mut self, message: &Value) -> Result<(), McpError> {
        self.sent.push(message.clone());
        Ok(())
    }

    fn receive(&mut self, _: Duration) -> Result<Value, McpError> {
        self.replies.pop_front().ok_or(McpError::Timeout)
    }
}

fn info() -> Implementation {
    Implementation {
        name: "compuse".to_owned(),
        version: "0".to_owned(),
    }
}

fn script(replies: Vec<Value>) -> Scripted {
    Scripted {
        replies: replies.into(),
        sent: Vec::new(),
    }
}

fn connect(replies: Vec<Value>) -> Result<Client<Scripted>, McpError> {
    Client::connect(script(replies), "s", info(), Duration::from_secs(1))
}

#[test]
fn unsupported_version_with_a_legacy_overlap_falls_back() {
    let client = connect(vec![
        json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32022, "message": "no", "data": { "supported": ["2025-06-18"], "requested": "2026-07-28" } } }),
        json!({ "jsonrpc": "2.0", "id": 2, "result": { "protocolVersion": "2025-06-18", "capabilities": {} } }),
    ])
    .unwrap();
    assert_eq!(
        client.negotiated(),
        &Negotiated::Legacy("2025-06-18".to_owned())
    );
}

#[test]
fn no_common_version_is_an_error() {
    let error = connect(vec![json!({
        "jsonrpc": "2.0", "id": 1,
        "error": { "code": -32022, "message": "no", "data": { "supported": ["2030-01-01"], "requested": "2026-07-28" } }
    })])
    .err();
    assert_eq!(
        error,
        Some(McpError::NoCommonVersion(vec!["2030-01-01".to_owned()]))
    );
}

#[test]
fn every_stateless_request_carries_meta_and_server_requests_are_answered() {
    let transport = script(vec![
        json!({ "jsonrpc": "2.0", "id": 1, "result": { "resultType": "complete", "supportedVersions": ["2026-07-28"], "capabilities": {}, "ttlMs": 0, "cacheScope": "private" } }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "ping" }),
        json!({ "jsonrpc": "2.0", "id": 7, "result": {} }),
        json!({ "jsonrpc": "2.0", "id": 2, "result": { "tools": [] } }),
    ]);
    let mut client = Client::connect(transport, "s", info(), Duration::from_secs(1)).unwrap();
    assert!(client.list_tools().unwrap().is_empty());
    let sent = client.into_transport().sent;
    for request in sent
        .iter()
        .filter(|message| message.get("method").is_some())
    {
        assert_eq!(
            request["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"],
            "2026-07-28"
        );
        assert!(
            request["params"]["_meta"]["io.modelcontextprotocol/clientCapabilities"].is_object()
        );
    }
    assert!(sent.contains(&json!({ "jsonrpc": "2.0", "id": 99, "result": {} })));
}

#[test]
fn a_silent_server_times_out() {
    assert_eq!(connect(Vec::new()).err(), Some(McpError::Timeout));
}

#[test]
fn rpc_errors_are_reported_without_unbounded_text() {
    let mut client = connect(vec![
        json!({ "jsonrpc": "2.0", "id": 1, "result": { "supportedVersions": ["2026-07-28"], "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "id": 2, "error": { "code": -32602, "message": "x".repeat(10_000) } }),
    ])
    .unwrap();
    let Err(McpError::Rpc { code, message, .. }) = client.list_tools() else {
        panic!("expected an rpc error");
    };
    assert_eq!(code, -32602);
    assert_eq!(message.len(), 200);
}
