use std::io::{BufRead, Write};
use std::path::PathBuf;

use compuse_agent::{Backend, ObservationBudget, Policy, Risk, Snapshot, SnapshotId, parse_plan};
use compuse_companion::{WorldStore, search_items};
use compuse_switchboard::{Spool, Switchboard};
use serde_json::{Value, json};

use crate::args::Arguments;
use crate::companion::printable;
use crate::sessions::{data_directory, now_ms};

const PROTOCOL_VERSION: &str = "2025-03-26";
const COMPUTER_PROTOCOL_VERSION: &str = "2024-11-05";
const HOOK_AUTHORITY_MS: u64 = 10_000;

const BLOCKED_APPS: [&str; 16] = [
    "compuse.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "windowsterminal.exe",
    "wt.exe",
    "conhost.exe",
    "regedit.exe",
    "credentialuibroker.exe",
    "consent.exe",
    "lockapp.exe",
    "1password.exe",
    "keepass.exe",
    "keepassxc.exe",
    "bitwarden.exe",
    "sechealthui.exe",
];

struct LiveWindow {
    app: String,
    backend: Box<dyn Backend>,
}

struct ComputerSession {
    view: u32,
    last_snapshot: Option<Snapshot>,
    bound: Option<LiveWindow>,
}

impl ComputerSession {
    fn new() -> Self {
        Self {
            view: 0,
            last_snapshot: None,
            bound: None,
        }
    }

    fn clear(&mut self) {
        self.view = 0;
        self.last_snapshot = None;
        self.bound = None;
    }

    fn bind(&mut self, app: String, backend: Box<dyn Backend>) {
        self.view = 0;
        self.last_snapshot = None;
        self.bound = Some(LiveWindow { app, backend });
    }
}

pub fn run(_arguments: &Arguments) -> Result<(), String> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut line = String::new();
    let mut session = ComputerSession::new();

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
        if let Some(reply) = handle_computer_line(trimmed, &mut session) {
            let text = serde_json::to_string(&reply).map_err(|error| error.to_string())?;
            writeln!(writer, "{text}").map_err(|error| format!("stdout write failed: {error}"))?;
            writer
                .flush()
                .map_err(|error| format!("stdout flush failed: {error}"))?;
        }
    }
    Ok(())
}

pub(crate) fn is_blocked_app(name: &str) -> bool {
    let trimmed = name.trim().to_ascii_lowercase();
    let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(&trimmed);
    let with_exe = if base.ends_with(".exe") {
        base.to_owned()
    } else {
        format!("{base}.exe")
    };
    BLOCKED_APPS.contains(&with_exe.as_str())
}

fn handle_computer_line(line: &str, session: &mut ComputerSession) -> Option<Value> {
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
        "initialize" => Some(rpc_result(
            id,
            json!({
                "protocolVersion": COMPUTER_PROTOCOL_VERSION,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "compuse",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )),
        "ping" => Some(rpc_result(id, json!({}))),
        "tools/list" => Some(rpc_result(id, json!({ "tools": computer_tool_catalog() }))),
        "tools/call" => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            Some(rpc_result(id, call_computer_tool(&params, session)))
        }
        other => Some(rpc_error(id, -32601, &format!("unknown method {other}"))),
    }
}

fn computer_tool_catalog() -> Value {
    json!([
        {
            "name": "apps",
            "description": "List safe open desktop windows ({}) or bind a target window ({\"select\": \"<app.exe or pid>\"}).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "select": {
                        "type": "string",
                        "description": "Executable name (e.g. notepad.exe) or numeric PID of the target window."
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "computer",
            "description": "Observe the bound window, execute up to 10 validated actions against the current single-use view, or stop and clear the binding.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_screenshot": {
                        "type": "boolean",
                        "description": "Include a window screenshot along with the accessibility snapshot."
                    },
                    "view": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "Current single-use view number returned by the last observation."
                    },
                    "actions": {
                        "type": "array",
                        "maxItems": 10,
                        "items": { "type": "object" },
                        "description": "Validated compuse_agent actions to run in order against the current view."
                    },
                    "confirmed": {
                        "type": "boolean",
                        "description": "Set true only after explicit user confirmation for risky actions."
                    },
                    "stop": {
                        "type": "boolean",
                        "description": "Clear the bound window and reset the view counter."
                    }
                },
                "additionalProperties": false
            }
        }
    ])
}

fn call_computer_tool(params: &Value, session: &mut ComputerSession) -> Value {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return tool_error("missing tool name");
    };
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    match name {
        "apps" => handle_apps(&args, session),
        "computer" => handle_computer(&args, session),
        other => tool_error(&format!("unknown tool {other}")),
    }
}

fn handle_apps(args: &Value, session: &mut ComputerSession) -> Value {
    if let Some(select_value) = args.get("select") {
        let Some(query) = select_value
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        else {
            return tool_error("apps 'select' must be a non-empty string");
        };
        if query.parse::<u32>().is_err() && is_blocked_app(query) {
            return tool_error(&format!("refused: blocked process {}", printable(query)));
        }
        return select_window(query, session);
    }
    list_safe_windows()
}

#[cfg(windows)]
fn list_safe_windows() -> Value {
    let items: Vec<Value> = compuse_windows::desktop::list_windows()
        .into_iter()
        .filter(|win| !is_blocked_app(&win.image_name))
        .map(|win| {
            json!({
                "app": win.image_name,
                "pid": win.process_id,
                "title": printable(&win.title),
                "foreground": win.is_foreground,
                "minimized": win.is_minimized
            })
        })
        .collect();
    let text = serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".to_owned());
    tool_ok(&text)
}

#[cfg(not(windows))]
fn list_safe_windows() -> Value {
    tool_error("compuse mcp desktop control is currently supported on Windows only")
}

#[cfg(windows)]
fn select_window(query: &str, session: &mut ComputerSession) -> Value {
    let windows = compuse_windows::desktop::list_windows();
    let matched = if let Ok(pid) = query.parse::<u32>() {
        windows.into_iter().find(|win| win.process_id == pid)
    } else {
        let needle = query.to_lowercase();
        let mut best: Option<(u8, compuse_windows::desktop::DesktopWindow)> = None;
        for win in windows {
            let img = win.image_name.to_lowercase();
            let stem = img.strip_suffix(".exe").unwrap_or(&img);
            let title = win.title.to_lowercase();
            let score = if img == needle || stem == needle {
                if win.is_foreground {
                    5
                } else if !win.is_minimized {
                    4
                } else {
                    3
                }
            } else if title.contains(&needle) {
                if win.is_foreground { 2 } else { 1 }
            } else {
                0
            };
            if score > 0
                && best
                    .as_ref()
                    .is_none_or(|(best_score, _)| score > *best_score)
            {
                best = Some((score, win));
            }
        }
        best.map(|(_, win)| win)
    };
    let Some(win) = matched else {
        return tool_error(&format!("no open window matches {}", printable(query)));
    };
    if is_blocked_app(&win.image_name) {
        return tool_error(&format!(
            "refused: blocked process {}",
            printable(&win.image_name)
        ));
    }
    let target = match compuse_windows::WindowTarget::from_raw_handle(win.hwnd) {
        Ok(target) => target,
        Err(error) => return tool_error(&format!("could not bind window: {error}")),
    };
    let backend = match compuse_windows::WindowsBackend::attach(target) {
        Ok(backend) => backend,
        Err(error) => return tool_error(&format!("could not attach backend: {error}")),
    };
    let app = win.image_name.clone();
    let pid = win.process_id;
    let title = printable(&win.title);
    let minimized = win.is_minimized;
    session.bind(app.clone(), Box::new(backend));
    let body = json!({
        "bound": {
            "app": app,
            "pid": pid,
            "title": title,
            "minimized": minimized
        }
    });
    let text = serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{}".to_owned());
    tool_ok(&text)
}

#[cfg(not(windows))]
fn select_window(_query: &str, _session: &mut ComputerSession) -> Value {
    tool_error("compuse mcp desktop control is currently supported on Windows only")
}

fn handle_computer(args: &Value, session: &mut ComputerSession) -> Value {
    if args.get("stop").and_then(Value::as_bool).unwrap_or(false) {
        session.clear();
        return json!({
            "content": [{ "type": "text", "text": "{\"stopped\":true}" }],
            "_meta": {
                "compuse/live": {
                    "view": 0,
                    "app": Value::Null,
                    "elements": 0
                }
            }
        });
    }
    let include_screenshot = args
        .get("include_screenshot")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if let Some(actions_value) = args.get("actions") {
        let Some(actions) = actions_value.as_array() else {
            return tool_error("refused: 'actions' must be an array");
        };
        let requested_view = args
            .get("view")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
        if session.view == 0
            || session.last_snapshot.is_none()
            || requested_view != Some(session.view)
        {
            let requested = requested_view.map_or_else(|| "none".to_owned(), |n| n.to_string());
            return tool_error(&format!(
                "refused: stale view {requested}; current view is {}. Call computer {{}} to observe first.",
                session.view
            ));
        }
        let confirmed = args
            .get("confirmed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        return execute_actions(session, actions, confirmed, include_screenshot);
    }
    observe_bound(session, include_screenshot)
}

fn observe_bound(session: &mut ComputerSession, include_screenshot: bool) -> Value {
    let Some(bound) = session.bound.as_mut() else {
        return tool_error("no window bound; call apps with {\"select\": \"...\"} first");
    };
    let raw = match bound.backend.snapshot() {
        Ok(raw) => raw,
        Err(error) => return tool_error(&format!("snapshot failed: {error:?}")),
    };
    let next_view = session.view.saturating_add(1);
    let snapshot = Snapshot::build(SnapshotId(next_view), raw, ObservationBudget::default());
    let element_count = snapshot.elements().len();
    let app = bound.app.clone();
    let image = if include_screenshot || element_count == 0 {
        bound
            .backend
            .capture_png_data_url()
            .and_then(|url| parse_image_data_url(&url))
    } else {
        None
    };
    let text = snapshot.render();
    session.view = next_view;
    session.last_snapshot = Some(snapshot);
    let mut content = vec![json!({ "type": "text", "text": text })];
    if let Some(image_block) = image {
        content.push(image_block);
    }
    json!({
        "content": content,
        "_meta": {
            "compuse/live": {
                "view": next_view,
                "app": app,
                "elements": element_count
            }
        }
    })
}

fn execute_actions(
    session: &mut ComputerSession,
    actions: &[Value],
    confirmed: bool,
    include_screenshot: bool,
) -> Value {
    let Some(snapshot) = session.last_snapshot.as_ref() else {
        return tool_error("refused: no active snapshot; call computer {} first");
    };
    let Some(bound) = session.bound.as_mut() else {
        return tool_error("refused: no window bound; call apps with {\"select\": \"...\"} first");
    };
    let plan_json = json!({
        "snapshot": format!("s{}", session.view),
        "status": "continue",
        "actions": actions
    })
    .to_string();
    let policy = Policy::new([bound.app.as_str()]);
    let plan = match parse_plan(&plan_json, snapshot, &policy) {
        Ok(plan) => plan,
        Err(rejection) => {
            return tool_error(&format!(
                "{}",
                json!({
                    "outcome": "refused",
                    "reason": rejection.feedback()
                })
            ));
        }
    };
    let effective_risks: Vec<Risk> = plan
        .actions
        .iter()
        .map(|action| action.risk.max(bound.backend.input_risk(&action.command)))
        .collect();
    let blocked: Vec<Value> = plan
        .actions
        .iter()
        .zip(&effective_risks)
        .enumerate()
        .filter(|(_, (_, risk))| risk.requires_confirmation())
        .map(|(index, (action, risk))| {
            json!({
                "index": index,
                "action": action.command.kind(),
                "risk": risk.as_str()
            })
        })
        .collect();
    if !blocked.is_empty() && !confirmed {
        return tool_error(&format!(
            "{}",
            json!({
                "outcome": "refused",
                "reason": "confirmation_required",
                "actions": blocked,
                "instruction": "Ask the user to confirm these risky actions, then retry with confirmed: true."
            })
        ));
    }
    let before_fingerprint = snapshot.fingerprint();
    let before_visual = bound.backend.visual_fingerprint();
    let mut receipts = Vec::with_capacity(plan.actions.len());
    let mut had_failure = false;
    for (index, (action, risk)) in plan.actions.iter().zip(&effective_risks).enumerate() {
        let target_handle = action.target.as_ref().map(|(_, handle)| handle);
        match bound.backend.perform(target_handle, &action.command) {
            Ok(()) => receipts.push(json!({
                "index": index,
                "action": action.command.kind(),
                "risk": risk.as_str(),
                "status": "ok"
            })),
            Err(error) => {
                receipts.push(json!({
                    "index": index,
                    "action": action.command.kind(),
                    "risk": risk.as_str(),
                    "status": "failed",
                    "error": format!("{error:?}")
                }));
                had_failure = true;
                break;
            }
        }
    }
    let next_view = session.view.saturating_add(1);
    let app = bound.app.clone();
    let raw = match bound.backend.snapshot() {
        Ok(raw) => raw,
        Err(error) => {
            session.view = next_view;
            session.last_snapshot = None;
            return json!({
                "isError": true,
                "content": [{
                    "type": "text",
                    "text": format!("{}", json!({
                        "outcome": "failed",
                        "receipts": receipts,
                        "error": format!("post-action snapshot failed: {error:?}")
                    }))
                }],
                "_meta": {
                    "compuse/live": {
                        "view": next_view,
                        "app": app,
                        "elements": 0
                    }
                }
            });
        }
    };
    let new_snapshot = Snapshot::build(SnapshotId(next_view), raw, ObservationBudget::default());
    let after_fingerprint = new_snapshot.fingerprint();
    let after_visual = before_visual.and_then(|_| bound.backend.visual_fingerprint());
    let effect_observed = after_fingerprint != before_fingerprint
        || matches!((before_visual, after_visual), (Some(before), Some(after)) if before != after);
    let outcome = if had_failure {
        "failed"
    } else if effect_observed {
        "committed"
    } else {
        "indeterminate"
    };
    let element_count = new_snapshot.elements().len();
    let image = if include_screenshot || element_count == 0 {
        bound
            .backend
            .capture_png_data_url()
            .and_then(|url| parse_image_data_url(&url))
    } else {
        None
    };
    let summary = json!({
        "outcome": outcome,
        "effect_observed": effect_observed,
        "receipts": receipts
    });
    let text = format!("{summary}\n\n{}", new_snapshot.render());
    session.view = next_view;
    session.last_snapshot = Some(new_snapshot);
    let mut content = vec![json!({ "type": "text", "text": text })];
    if let Some(image_block) = image {
        content.push(image_block);
    }
    let mut reply = json!({
        "content": content,
        "_meta": {
            "compuse/live": {
                "view": next_view,
                "app": app,
                "elements": element_count
            }
        }
    });
    if had_failure {
        reply["isError"] = Value::Bool(true);
    }
    reply
}

fn parse_image_data_url(data_url: &str) -> Option<Value> {
    let rest = data_url.strip_prefix("data:")?;
    let (meta, raw_data) = rest.split_once(',')?;
    let mime_type = meta.strip_suffix(";base64")?;
    if mime_type.is_empty() || raw_data.is_empty() {
        return None;
    }
    Some(json!({
        "type": "image",
        "data": raw_data,
        "mimeType": mime_type
    }))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use compuse_agent::{
        BackendError, Bounds, Capabilities, Capability, Command, ElementHandle, ElementStates,
        RawElement, RawSnapshot, Role,
    };

    struct FakeBackend {
        app: String,
        elements: Vec<RawElement>,
        performed: Vec<Command>,
        mutate_on_perform: bool,
        visual_hash: u64,
        jpeg_data_url: Option<String>,
    }

    impl FakeBackend {
        fn with_elements(app: &str, elements: Vec<RawElement>) -> Self {
            Self {
                app: app.to_owned(),
                elements,
                performed: Vec::new(),
                mutate_on_perform: true,
                visual_hash: 1,
                jpeg_data_url: Some("data:image/jpeg;base64,/9j/4AAQ".to_owned()),
            }
        }
    }

    impl Backend for FakeBackend {
        fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
            Ok(RawSnapshot {
                application: self.app.clone(),
                elements: self.elements.clone(),
            })
        }

        fn perform(
            &mut self,
            _target: Option<&ElementHandle>,
            command: &Command,
        ) -> Result<(), BackendError> {
            self.performed.push(command.clone());
            if self.mutate_on_perform {
                if let Some(first) = self.elements.first_mut() {
                    first.value = Some(format!("step-{}", self.performed.len()));
                }
                self.visual_hash = self.visual_hash.wrapping_add(1);
            }
            Ok(())
        }

        fn capture_png_data_url(&mut self) -> Option<String> {
            self.jpeg_data_url.clone()
        }

        fn visual_fingerprint(&mut self) -> Option<u64> {
            Some(self.visual_hash)
        }
    }

    fn button(id: &str, name: &str) -> RawElement {
        RawElement {
            handle: ElementHandle::new(id.as_bytes()),
            depth: 0,
            role: Role::Button,
            name: name.to_owned(),
            value: None,
            is_password: false,
            states: ElementStates {
                enabled: true,
                ..ElementStates::default()
            },
            capabilities: Capabilities::of(&[Capability::Invoke]),
            bounds: Bounds {
                x: 0,
                y: 0,
                width: 80,
                height: 30,
            },
            automation_id: None,
        }
    }

    fn password_field(id: &str, name: &str) -> RawElement {
        RawElement {
            handle: ElementHandle::new(id.as_bytes()),
            depth: 0,
            role: Role::Edit,
            name: name.to_owned(),
            value: None,
            is_password: true,
            states: ElementStates {
                enabled: true,
                ..ElementStates::default()
            },
            capabilities: Capabilities::of(&[Capability::SetValue, Capability::Focus]),
            bounds: Bounds {
                x: 0,
                y: 40,
                width: 160,
                height: 30,
            },
            automation_id: None,
        }
    }

    #[test]
    fn initialize_ping_notification_and_tools_list() {
        let mut session = ComputerSession::new();
        let init = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(init["jsonrpc"], "2.0");
        assert_eq!(init["id"], 1);
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init["result"]["capabilities"]["tools"], json!({}));
        assert_eq!(init["result"]["serverInfo"]["name"], "compuse");
        assert_eq!(
            init["result"]["serverInfo"]["version"],
            env!("CARGO_PKG_VERSION")
        );

        let notification = handle_computer_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &mut session,
        );
        assert!(notification.is_none());

        let ping =
            handle_computer_line(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#, &mut session)
                .unwrap();
        assert_eq!(ping["result"], json!({}));

        let list = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            &mut session,
        )
        .unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "apps");
        assert_eq!(tools[1]["name"], "computer");
        assert!(tools[0]["inputSchema"]["properties"]["select"].is_object());
        assert!(tools[1]["inputSchema"]["properties"]["actions"].is_object());
    }

    #[test]
    fn blocked_process_filter_blocks_shells_and_password_managers() {
        for blocked in [
            "compuse.exe",
            "CMD.EXE",
            "cmd",
            "C:\\Windows\\System32\\powershell.exe",
            "pwsh.exe",
            "windowsterminal.exe",
            "wt.exe",
            "conhost.exe",
            "regedit.exe",
            "credentialuibroker.exe",
            "consent.exe",
            "lockapp.exe",
            "1Password.exe",
            "keepass.exe",
            "keepassxc.exe",
            "bitwarden.exe",
            "sechealthui.exe",
        ] {
            assert!(is_blocked_app(blocked), "expected blocked: {blocked}");
        }
        for allowed in ["notepad.exe", "calc.exe", "chrome.exe", "code.exe"] {
            assert!(!is_blocked_app(allowed), "expected allowed: {allowed}");
        }
        let mut session = ComputerSession::new();
        let reply = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"apps","arguments":{"select":"powershell.exe"}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(reply["result"]["isError"], true);
        assert!(
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("blocked process")
        );
    }

    #[test]
    fn stale_view_rejected_and_stop_resets_session() {
        let mut session = ComputerSession::new();
        let stale = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"key","keys":"ctrl+a"}]}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(stale["result"]["isError"], true);
        assert!(
            stale["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("stale view")
        );

        session.bind(
            "notepad.exe".to_owned(),
            Box::new(FakeBackend::with_elements(
                "notepad.exe",
                vec![button("b1", "Save")],
            )),
        );
        let obs = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"computer","arguments":{"include_screenshot":true}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(obs["result"]["_meta"]["compuse/live"]["view"], 1);
        assert_eq!(obs["result"]["_meta"]["compuse/live"]["app"], "notepad.exe");
        assert_eq!(obs["result"]["_meta"]["compuse/live"]["elements"], 1);
        assert_eq!(obs["result"]["content"][1]["type"], "image");
        assert_eq!(obs["result"]["content"][1]["mimeType"], "image/jpeg");

        let wrong_view = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"computer","arguments":{"view":99,"actions":[{"do":"invoke","ref":"e1"}]}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(wrong_view["result"]["isError"], true);
        assert!(
            wrong_view["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("stale view 99")
        );

        let act = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"invoke","ref":"e1"}]}}}"#,
            &mut session,
        )
        .unwrap();
        assert!(act["result"].get("isError").is_none());
        assert_eq!(act["result"]["_meta"]["compuse/live"]["view"], 2);
        assert!(
            act["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"outcome\":\"committed\"")
        );

        let replay = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"invoke","ref":"e1"}]}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(replay["result"]["isError"], true);
        assert!(
            replay["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("stale view 1")
        );

        let stop = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"computer","arguments":{"stop":true}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(stop["result"]["_meta"]["compuse/live"]["view"], 0);
        assert!(stop["result"]["_meta"]["compuse/live"]["app"].is_null());
        assert_eq!(session.view, 0);
        assert!(session.bound.is_none());
        assert!(session.last_snapshot.is_none());
    }

    #[test]
    fn risky_action_requires_confirmation_and_password_target_is_refused() {
        let mut session = ComputerSession::new();
        session.bind(
            "notepad.exe".to_owned(),
            Box::new(FakeBackend::with_elements(
                "notepad.exe",
                vec![
                    button("b1", "Delete file"),
                    password_field("p1", "Password"),
                ],
            )),
        );
        let obs = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"computer","arguments":{}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(obs["result"]["_meta"]["compuse/live"]["view"], 1);

        let unconfirmed = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"invoke","ref":"e1"}],"confirmed":false}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(unconfirmed["result"]["isError"], true);
        assert!(
            unconfirmed["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("confirmation_required")
        );

        let password_refused = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"set_value","ref":"e2","text":"secret"}],"confirmed":true}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(password_refused["result"]["isError"], true);
        let password_text = password_refused["result"]["content"][0]["text"]
            .as_str()
            .unwrap();
        assert!(password_text.contains("password field"));
        assert!(!password_text.contains("secret"));

        let confirmed = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"invoke","ref":"e1"}],"confirmed":true}}}"#,
            &mut session,
        )
        .unwrap();
        assert!(confirmed["result"].get("isError").is_none());
        assert_eq!(confirmed["result"]["_meta"]["compuse/live"]["view"], 2);
    }

    #[test]
    fn unknown_tool_invalid_method_and_invalid_json_handled() {
        let mut session = ComputerSession::new();
        let unknown_tool = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(unknown_tool["result"]["isError"], true);
        assert!(
            unknown_tool["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("unknown tool nope")
        );

        let bad_method = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"bogus/method"}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(bad_method["error"]["code"], -32601);

        let bad_json = handle_computer_line("{not json", &mut session).unwrap();
        assert_eq!(bad_json["error"]["code"], -32700);
        assert!(bad_json["id"].is_null());

        let missing_method =
            handle_computer_line(r#"{"jsonrpc":"2.0","id":3}"#, &mut session).unwrap();
        assert_eq!(missing_method["error"]["code"], -32600);
    }

    #[test]
    fn empty_snapshot_auto_attaches_screenshot_and_reports_indeterminate() {
        let mut session = ComputerSession::new();
        let mut backend = FakeBackend::with_elements("canvas.exe", Vec::new());
        backend.mutate_on_perform = false;
        session.bind("canvas.exe".to_owned(), Box::new(backend));

        let obs = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"computer","arguments":{}}}"#,
            &mut session,
        )
        .unwrap();
        assert_eq!(obs["result"]["_meta"]["compuse/live"]["elements"], 0);
        assert_eq!(obs["result"]["content"][1]["type"], "image");

        let act = handle_computer_line(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"computer","arguments":{"view":1,"actions":[{"do":"click_point","x":500,"y":500}]}}}"#,
            &mut session,
        )
        .unwrap();
        assert!(
            act["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"outcome\":\"indeterminate\"")
        );
    }
}
