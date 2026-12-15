use std::io::{BufRead, Write};
use std::path::PathBuf;

use compuse_companion::{WorldStore, search_items};
use compuse_switchboard::{Spool, Switchboard};
use serde_json::{Value, json};

use crate::args::Arguments;
use crate::sessions::{data_directory, now_ms};

const PROTOCOL_VERSION: &str = "2025-03-26";
const HOOK_AUTHORITY_MS: u64 = 10_000;

pub fn serve(arguments: &Arguments) -> Result<(), String> {
    let base = data_directory()
        .ok_or_else(|| "cannot find a data directory; set COMPUSE_HOME".to_owned())?;
    let world_path = arguments
        .value("world")
        .map(PathBuf::from)
        .unwrap_or_else(|| base.join("world.json"));
    let spool_path = base.join("sessions");

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        let read = reader
            .read_line(&mut line)
            .map_err(|error| format!("stdin read failed: {error}"))?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(reply) = handle_line(trimmed, &spool_path, &world_path) {
            let text = serde_json::to_string(&reply).map_err(|error| error.to_string())?;
            writeln!(writer, "{text}").map_err(|error| format!("stdout write failed: {error}"))?;
            writer
                .flush()
                .map_err(|error| format!("stdout flush failed: {error}"))?;
        }
    }
    Ok(())
}

fn handle_line(line: &str, spool_path: &PathBuf, world_path: &PathBuf) -> Option<Value> {
    let message: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(error) => return Some(rpc_error(Value::Null, -32700, &error.to_string())),
    };
    let id = message.get("id")?.clone();
    let method = match message.get("method").and_then(Value::as_str) {
        Some(method) => method,
        None => return Some(rpc_error(id, -32600, "missing method")),
    };
    match method {
        "initialize" => {
            let version = message
                .get("params")
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            Some(rpc_result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "compuse",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            ))
        }
        "tools/list" => Some(rpc_result(id, json!({ "tools": tool_catalog() }))),
        "tools/call" => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            Some(rpc_result(id, call_tool(&params, spool_path, world_path)))
        }
        "ping" => Some(rpc_result(id, json!({}))),
        other => Some(rpc_error(id, -32601, &format!("unknown method {other}"))),
    }
}

fn tool_catalog() -> Value {
    let read_only = json!({
        "readOnlyHint": true,
        "destructiveHint": false,
        "idempotentHint": true,
        "openWorldHint": false
    });
    json!([
        {
            "name": "compuse_sessions",
            "description": "Return prioritized Claude Code and Codex sessions needing attention from the local switchboard.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "annotations": read_only
        },
        {
            "name": "compuse_items",
            "description": "List open (or all) requests, commitments, questions, deadlines, and alerts from the local companion world.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_closed": { "type": "boolean" }
                }
            },
            "annotations": read_only
        },
        {
            "name": "compuse_recall",
            "description": "Search redacted local companion memory for matching requests, commitments, and evidence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            },
            "annotations": read_only
        }
    ])
}

fn call_tool(params: &Value, spool_path: &PathBuf, world_path: &PathBuf) -> Value {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return tool_error("missing tool name");
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match name {
        "compuse_sessions" => {
            let spool = Spool::new(spool_path);
            let mut board = Switchboard::new(HOOK_AUTHORITY_MS);
            if let Err(error) = spool.load(&mut board) {
                return tool_error(&format!("could not read sessions: {error}"));
            }
            let queue = board.queue();
            let text = serde_json::to_string_pretty(&queue).unwrap_or_else(|_| "[]".to_owned());
            tool_ok(&text)
        }
        "compuse_items" => {
            let include_closed = args
                .get("include_closed")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let store = WorldStore::new(world_path);
            let world = match crate::storage::load_world(&store) {
                Ok(world) => world,
                Err(error) => return tool_error(&format!("could not read world: {error}")),
            };
            let now = now_ms();
            let items: Vec<_> = if include_closed {
                world.items().collect()
            } else {
                world.open_items(now).collect()
            };
            let text = serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".to_owned());
            tool_ok(&text)
        }
        "compuse_recall" => {
            let Some(query) = args.get("query").and_then(Value::as_str) else {
                return tool_error("compuse_recall requires a string 'query'");
            };
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(20)
                .clamp(1, 200);
            let store = WorldStore::new(world_path);
            let world = match crate::storage::load_world(&store) {
                Ok(world) => world,
                Err(error) => return tool_error(&format!("could not read world: {error}")),
            };
            let matches = search_items(&world, query, limit);
            let text = serde_json::to_string_pretty(&matches).unwrap_or_else(|_| "[]".to_owned());
            tool_ok(&text)
        }
        other => tool_error(&format!("unknown tool {other}")),
    }
}

fn tool_ok(text: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }]
    })
}

fn tool_error(message: &str) -> Value {
    json!({
        "isError": true,
        "content": [{ "type": "text", "text": message }]
    })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}
