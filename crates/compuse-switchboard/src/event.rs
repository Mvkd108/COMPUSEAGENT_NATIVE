use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::redact::redact;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    NeedsApproval,
    NeedsInput,
    Failed,
    Finished,
    Running,
    Idle,
    Ended,
}

impl SessionState {
    pub fn needs_attention(self) -> bool {
        matches!(
            self,
            Self::NeedsApproval | Self::NeedsInput | Self::Failed | Self::Finished
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeedsApproval => "needs_approval",
            Self::NeedsInput => "needs_input",
            Self::Failed => "failed",
            Self::Finished => "finished",
            Self::Running => "running",
            Self::Idle => "idle",
            Self::Ended => "ended",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    ClaudeCode,
    Codex,
    Terminal,
}

impl Agent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude_code",
            Self::Codex => "codex",
            Self::Terminal => "terminal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Hook,
    Screen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signal {
    pub agent: Agent,
    pub session: String,
    pub source: Source,
    pub state: SessionState,
    pub reason: String,
    pub cwd: Option<String>,
    pub at_ms: u64,
}

impl Signal {
    pub fn key(&self) -> String {
        format!("{}-{}", self.agent.as_str(), self.session)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventError {
    NotJson,
    MissingSession,
    InvalidSession,
}

impl std::fmt::Display for EventError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::NotJson => "the event is not a JSON object",
            Self::MissingSession => "the event has no session id",
            Self::InvalidSession => "the session id has characters outside A-Z a-z 0-9 _ -",
        })
    }
}

impl std::error::Error for EventError {}

const REASON_LIMIT: usize = 160;

pub(crate) fn reason_text(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = redact(&line);
    if clean.chars().count() <= REASON_LIMIT {
        clean
    } else {
        let mut cut: String = clean.chars().take(REASON_LIMIT - 1).collect();
        cut.push('…');
        cut
    }
}

pub(crate) fn valid_session(session: &str) -> bool {
    !session.is_empty()
        && session.len() <= 128
        && session
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn object(json: &str) -> Result<serde_json::Map<String, Value>, EventError> {
    match serde_json::from_str(json) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(EventError::NotJson),
    }
}

fn session_of(map: &serde_json::Map<String, Value>, field: &str) -> Result<String, EventError> {
    let session = map
        .get(field)
        .and_then(Value::as_str)
        .ok_or(EventError::MissingSession)?;
    if valid_session(session) {
        Ok(session.to_owned())
    } else {
        Err(EventError::InvalidSession)
    }
}

fn text<'a>(map: &'a serde_json::Map<String, Value>, field: &str) -> Option<&'a str> {
    map.get(field).and_then(Value::as_str)
}

pub fn from_claude_hook(json: &str, at_ms: u64) -> Result<Option<Signal>, EventError> {
    let map = object(json)?;
    let session = session_of(&map, "session_id")?;
    let event = text(&map, "hook_event_name").unwrap_or("");
    let notification =
        |fallback: &str| text(&map, "message").map_or_else(|| fallback.to_owned(), reason_text);
    let decided = match event {
        "Notification" => match text(&map, "notification_type").unwrap_or("") {
            "permission_prompt" => Some((
                SessionState::NeedsApproval,
                notification("is asking for permission"),
            )),
            "idle_prompt"
            | "agent_needs_input"
            | "elicitation_dialog"
            | "elicitation_url_dialog" => Some((
                SessionState::NeedsInput,
                notification("is waiting for your input"),
            )),
            "agent_completed" => Some((SessionState::Finished, notification("finished"))),
            "auth_storage_failure" => Some((
                SessionState::Failed,
                notification("could not store its sign-in"),
            )),
            _ => None,
        },
        "PermissionRequest" => {
            let tool = text(&map, "tool_name")
                .map(reason_text)
                .unwrap_or_else(|| "a tool".to_owned());
            Some((
                SessionState::NeedsApproval,
                format!("wants permission to use {tool}"),
            ))
        }
        "Stop" => Some((SessionState::Finished, "finished its turn".to_owned())),
        "StopFailure" => Some((SessionState::Failed, "stopped with an error".to_owned())),
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure"
        | "PostToolBatch" | "PermissionDenied" | "SubagentStart" | "PreCompact" | "PostCompact" => {
            Some((SessionState::Running, "working".to_owned()))
        }
        "SessionStart" => Some((SessionState::Idle, "started".to_owned())),
        "SessionEnd" => Some((SessionState::Ended, "ended".to_owned())),
        _ => None,
    };
    Ok(decided.map(|(state, reason)| Signal {
        agent: Agent::ClaudeCode,
        session,
        source: Source::Hook,
        state,
        reason,
        cwd: text(&map, "cwd").map(str::to_owned),
        at_ms,
    }))
}

pub fn from_codex_notify(json: &str, at_ms: u64) -> Result<Option<Signal>, EventError> {
    let map = object(json)?;
    let session = session_of(&map, "thread-id")?;
    let decided = match text(&map, "type").unwrap_or("") {
        "agent-turn-complete" => Some((SessionState::Finished, "finished its turn".to_owned())),
        "approval-requested" => Some((
            SessionState::NeedsApproval,
            "is asking for approval".to_owned(),
        )),
        _ => None,
    };
    Ok(decided.map(|(state, reason)| Signal {
        agent: Agent::Codex,
        session,
        source: Source::Hook,
        state,
        reason,
        cwd: text(&map, "cwd").map(str::to_owned),
        at_ms,
    }))
}
