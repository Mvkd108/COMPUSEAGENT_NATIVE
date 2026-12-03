use std::io::Read;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use compuse_switchboard::{Spool, Switchboard, from_claude_hook, from_codex_notify};

use crate::args::Arguments;

const HOOK_INPUT_LIMIT: u64 = 1 << 20;
const HOOK_AUTHORITY_MS: u64 = 10_000;
const RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;

const CLAUDE_EVENTS: [&str; 8] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PermissionRequest",
    "Notification",
    "Stop",
    "StopFailure",
    "SessionEnd",
];

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

pub(crate) fn data_directory() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("COMPUSE_HOME") {
        return Some(PathBuf::from(home));
    }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("compuse"));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|home| home.join("Library/Application Support/compuse"));
    }
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".local/state")))
        .map(|base| base.join("compuse"))
}

fn spool() -> Result<Spool, String> {
    data_directory()
        .map(|directory| Spool::new(directory.join("sessions")))
        .ok_or_else(|| "cannot find a data directory; set COMPUSE_HOME".to_owned())
}

pub fn hook(arguments: &Arguments) -> Result<(), String> {
    if let Some(agent) = arguments.value("config") {
        return print_config(agent);
    }
    let _ = record(arguments);
    Ok(())
}

fn record(arguments: &Arguments) -> Option<()> {
    let at = now_ms();
    let signal = match arguments.positional.first().map(String::as_str) {
        Some("claude") => {
            let mut input = String::new();
            std::io::stdin()
                .take(HOOK_INPUT_LIMIT)
                .read_to_string(&mut input)
                .ok()?;
            from_claude_hook(&input, at).ok()??
        }
        Some("codex") => from_codex_notify(arguments.positional.last()?, at).ok()??,
        _ => return None,
    };
    spool().ok()?.record(&signal).ok()
}

fn print_config(agent: &str) -> Result<(), String> {
    match agent {
        "claude" => {
            let handler = serde_json::json!([{ "hooks": [{ "type": "command", "command": "compuse hook claude", "async": true }] }]);
            let hooks: serde_json::Map<String, serde_json::Value> = CLAUDE_EVENTS
                .iter()
                .map(|event| ((*event).to_owned(), handler.clone()))
                .collect();
            println!(
                "Add this to ~/.claude/settings.json (merge with any hooks you already have):\n{}",
                serde_json::to_string_pretty(&serde_json::json!({ "hooks": hooks }))
                    .map_err(|error| error.to_string())?
            );
        }
        "codex" => println!(
            "Add this line to ~/.codex/config.toml:\nnotify = [\"compuse\", \"hook\", \"codex\"]"
        ),
        other => return Err(format!("unknown agent {other}; choose claude or codex")),
    }
    Ok(())
}

fn ago(now: u64, then: u64) -> String {
    let seconds = now.saturating_sub(then) / 1000;
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        _ => format!("{}h", seconds / 3600),
    }
}

pub fn show(arguments: &Arguments) -> Result<(), String> {
    let spool = spool()?;
    let now = now_ms();
    let _ = spool.prune(now.saturating_sub(RETENTION_MS));
    let mut board = Switchboard::new(HOOK_AUTHORITY_MS);
    spool
        .load(&mut board)
        .map_err(|error| format!("could not read {}: {error}", spool.directory().display()))?;
    let queue = board.queue();
    if arguments.value("format") == Some("json") {
        let text = serde_json::to_string_pretty(&queue).map_err(|error| error.to_string())?;
        println!("{text}");
        return Ok(());
    }
    let running = board
        .sessions()
        .filter(|view| !view.state.needs_attention())
        .count();
    if queue.is_empty() {
        println!("Nothing needs you. {running} session(s) running or idle.");
        return Ok(());
    }
    for (position, view) in queue.iter().enumerate() {
        let place = view
            .cwd
            .as_deref()
            .and_then(|cwd| std::path::Path::new(cwd).file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("?");
        println!(
            "{:>2}. {:<15} {:<12} {:<20} {:>4} ago  {}",
            position + 1,
            view.state.as_str(),
            view.agent.as_str(),
            place,
            ago(now, view.since_ms),
            view.reason
        );
    }
    println!("{running} other session(s) running or idle.");
    Ok(())
}
