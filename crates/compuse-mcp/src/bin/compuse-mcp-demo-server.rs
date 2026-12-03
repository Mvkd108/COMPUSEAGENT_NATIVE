use std::io::{BufRead, Write};

use serde_json::{Value, json};

const TOOLS: [(&str, &str); 3] = [
    ("echo", r#"{"readOnlyHint":true,"openWorldHint":false}"#),
    ("add", r#"{"readOnlyHint":true,"openWorldHint":false}"#),
    (
        "delete_note",
        r#"{"destructiveHint":true,"openWorldHint":false}"#,
    ),
];

fn tool(name: &str, hints: &str) -> Value {
    let schema = match name {
        "echo" => json!({
            "type": "object",
            "properties": { "text": { "type": "string", "maxLength": 1000 } },
            "required": ["text"],
            "additionalProperties": false
        }),
        "add" => json!({
            "type": "object",
            "properties": { "a": { "type": "number" }, "b": { "type": "number" } },
            "required": ["a", "b"]
        }),
        _ => json!({
            "type": "object",
            "properties": { "id": { "type": "integer", "minimum": 1 } },
            "required": ["id"]
        }),
    };
    json!({
        "name": name,
        "description": format!("demo tool {name}"),
        "inputSchema": schema,
        "annotations": serde_json::from_str::<Value>(hints).unwrap_or_default(),
    })
}

fn call(params: &Value) -> Value {
    let arguments = &params["arguments"];
    match params["name"].as_str().unwrap_or_default() {
        "echo" => json!({
            "resultType": "complete",
            "content": [{ "type": "text", "text": arguments["text"] }]
        }),
        "add" => {
            let sum =
                arguments["a"].as_f64().unwrap_or(0.0) + arguments["b"].as_f64().unwrap_or(0.0);
            json!({
                "resultType": "complete",
                "content": [{ "type": "text", "text": sum.to_string() }],
                "structuredContent": { "sum": sum }
            })
        }
        "delete_note" => json!({
            "resultType": "complete",
            "content": [{ "type": "text", "text": "no such note" }],
            "isError": true
        }),
        other => json!({ "error": format!("unknown tool {other}") }),
    }
}

fn respond(legacy: bool, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let method = message["method"].as_str().unwrap_or_default();
    let params = &message["params"];
    let version = params["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    let result = match (legacy, method) {
        (true, "initialize") => Ok(json!({
            "protocolVersion": "2025-11-25",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "demo", "version": "0" }
        })),
        (true, "server/discover") => Err(json!({ "code": -32601, "message": "Method not found" })),
        (false, _) if version != Some("2026-07-28") => Err(json!({
            "code": -32022,
            "message": "Unsupported protocol version",
            "data": { "supported": ["2026-07-28"], "requested": version }
        })),
        (false, "server/discover") => Ok(json!({
            "resultType": "complete",
            "supportedVersions": ["2026-07-28"],
            "capabilities": { "tools": {} },
            "instructions": "Demo server.",
            "ttlMs": 60000,
            "cacheScope": "public"
        })),
        (_, "tools/list") => {
            let start: usize = params["cursor"]
                .as_str()
                .and_then(|c| c.parse().ok())
                .unwrap_or(0);
            let page: Vec<Value> = TOOLS
                .iter()
                .skip(start)
                .take(2)
                .map(|(n, h)| tool(n, h))
                .collect();
            let mut result = json!({ "resultType": "complete", "tools": page, "ttlMs": 60000, "cacheScope": "public" });
            if start + 2 < TOOLS.len() {
                result["nextCursor"] = json!((start + 2).to_string());
            }
            Ok(result)
        }
        (_, "tools/call") => {
            let outcome = call(params);
            match outcome.get("error") {
                Some(text) => Err(json!({ "code": -32602, "message": text })),
                None => Ok(outcome),
            }
        }
        _ => Err(json!({ "code": -32601, "message": "Method not found" })),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    })
}

fn main() {
    let legacy = std::env::args().any(|argument| argument == "--legacy");
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { return };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(reply) = respond(legacy, &message) else {
            continue;
        };
        let log = json!({ "jsonrpc": "2.0", "method": "notifications/message", "params": { "level": "info", "data": "handled" } });
        if writeln!(stdout, "{log}\n{reply}")
            .and_then(|()| stdout.flush())
            .is_err()
        {
            return;
        }
    }
}
