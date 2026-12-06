mod cdp;
mod keys;
mod mapping;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use compuse_agent::{Backend, BackendError, Command, Direction, ElementHandle, RawSnapshot};
use serde_json::{Value, json};

pub use cdp::{CdpError, Connection};
pub use keys::events as key_events;
pub use mapping::{BrowserNode, document_order, has_sealed_ancestor, node_to_element};

const SCROLL_PIXELS: i32 = 240;
const SET_VALUE: &str = "function(value) { if (this.type === 'password') { return 'password'; } if (/(^|\\s)cc-(number|csc|exp)/i.test(this.getAttribute('autocomplete') || '')) { return 'password'; } this.focus(); const proto = Object.getPrototypeOf(this); const setter = Object.getOwnPropertyDescriptor(proto, 'value'); if (setter && setter.set) { setter.set.call(this, value); } else if (this.isContentEditable) { this.textContent = value; } else { this.value = value; } this.dispatchEvent(new Event('input', { bubbles: true })); this.dispatchEvent(new Event('change', { bubbles: true })); return 'ok'; }";
const CLICK: &str = "function() { this.scrollIntoView({ block: 'center', inline: 'center' }); this.click(); return 'ok'; }";
const SCROLL: &str = "function(dx, dy) { const target = (this === document.documentElement || this === document.body || this.nodeType === 9) ? window : this; target.scrollBy(dx, dy); return 'ok'; }";
const FIELD_KIND: &str = "function() { if (this.type === 'password') { return 'password'; } const tokens = (this.getAttribute('autocomplete') || '').toLowerCase().split(/\\s+/); return tokens.find((token) => /^cc-(number|csc|exp)/.test(token)) || ''; }";

enum FieldKind {
    Password,
    Card(String),
    Plain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectError {
    Endpoint(String),
    NoPage,
    Protocol(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Endpoint(detail) => {
                write!(formatter, "could not reach the DevTools endpoint: {detail}")
            }
            Self::NoPage => formatter.write_str("the browser has no page target"),
            Self::Protocol(detail) => write!(formatter, "DevTools protocol error: {detail}"),
        }
    }
}

impl std::error::Error for ConnectError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadError {
    NotAllowed,
    Folder(String),
    Protocol(String),
    TimedOut,
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAllowed => {
                formatter.write_str("only https links (or http on this computer) are fetched")
            }
            Self::Folder(detail) => write!(formatter, "job folder problem: {detail}"),
            Self::Protocol(detail) => write!(formatter, "DevTools protocol error: {detail}"),
            Self::TimedOut => formatter.write_str("the download did not finish in time"),
        }
    }
}

impl std::error::Error for DownloadError {}

const PARTIAL_DOWNLOAD: &str = "crdownload";

fn finished_files(folder: &Path) -> Result<HashMap<PathBuf, u64>, DownloadError> {
    let entries =
        std::fs::read_dir(folder).map_err(|error| DownloadError::Folder(error.to_string()))?;
    Ok(entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let metadata = entry.metadata().ok()?;
            (metadata.is_file()
                && path
                    .extension()
                    .is_none_or(|extension| extension != PARTIAL_DOWNLOAD))
            .then_some((path, metadata.len()))
        })
        .collect())
}

fn downloading(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == PARTIAL_DOWNLOAD)
        })
    })
}

pub struct BrowserBackend {
    connection: Connection,
}

impl BrowserBackend {
    pub fn connect(endpoint: &str, timeout: Duration) -> Result<Self, ConnectError> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .proxy(None)
            .build()
            .into();
        let list = format!("{}/json/list", endpoint.trim_end_matches('/'));
        let targets: Value = agent
            .get(&list)
            .call()
            .map_err(|error| ConnectError::Endpoint(error.to_string()))?
            .body_mut()
            .read_to_string()
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .ok_or_else(|| ConnectError::Endpoint("invalid /json/list response".to_owned()))?;
        let socket = targets
            .as_array()
            .into_iter()
            .flatten()
            .find(|target| target["type"] == "page")
            .and_then(|target| target["webSocketDebuggerUrl"].as_str())
            .ok_or(ConnectError::NoPage)?
            .to_owned();
        let mut connection = Connection::open(&socket, timeout)
            .map_err(|error| ConnectError::Protocol(error.to_string()))?;
        for method in [
            "DOM.enable",
            "Accessibility.enable",
            "Page.enable",
            "Runtime.enable",
        ] {
            connection
                .call(method, json!({}))
                .map_err(|error| ConnectError::Protocol(error.to_string()))?;
        }
        Ok(Self { connection })
    }

    pub fn navigate(&mut self, url: &str) -> Result<(), CdpError> {
        self.connection.call("Page.navigate", json!({"url": url}))?;
        for _ in 0..100 {
            let state = self.connection.call(
                "Runtime.evaluate",
                json!({"expression": "document.readyState", "returnByValue": true}),
            )?;
            if state["result"]["value"] == "complete" {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    pub fn download(
        &mut self,
        url: &str,
        folder: &Path,
        timeout: Duration,
    ) -> Result<PathBuf, DownloadError> {
        if compuse_agent::site_of(url).is_none() {
            return Err(DownloadError::NotAllowed);
        }
        let folder = folder
            .canonicalize()
            .map_err(|error| DownloadError::Folder(error.to_string()))?;
        let before = finished_files(&folder)?;
        let path = folder
            .to_str()
            .ok_or_else(|| DownloadError::Folder("path is not UTF-8".to_owned()))?;
        self.connection
            .call(
                "Browser.setDownloadBehavior",
                json!({"behavior": "allow", "downloadPath": path}),
            )
            .map_err(|error| DownloadError::Protocol(error.to_string()))?;
        let outcome = self.await_download(url, &folder, &before, timeout);
        let restored = self.connection.call(
            "Browser.setDownloadBehavior",
            json!({"behavior": "default"}),
        );
        let file = outcome?;
        restored.map_err(|error| DownloadError::Protocol(error.to_string()))?;
        Ok(file)
    }

    fn await_download(
        &mut self,
        url: &str,
        folder: &Path,
        before: &HashMap<PathBuf, u64>,
        timeout: Duration,
    ) -> Result<PathBuf, DownloadError> {
        self.connection
            .call("Page.navigate", json!({"url": url}))
            .map_err(|error| DownloadError::Protocol(error.to_string()))?;
        let deadline = Instant::now() + timeout;
        let mut last: Option<(PathBuf, u64)> = None;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
            let fresh = finished_files(folder)?
                .into_iter()
                .find(|(path, size)| before.get(path) != Some(size));
            match (fresh, &last) {
                (Some(current), Some(previous)) if current == *previous && !downloading(folder) => {
                    return Ok(current.0);
                }
                (current, _) => last = current,
            }
        }
        Err(DownloadError::TimedOut)
    }

    pub fn evaluate(&mut self, expression: &str) -> Result<Value, CdpError> {
        let reply = self.connection.call(
            "Runtime.evaluate",
            json!({"expression": expression, "returnByValue": true, "awaitPromise": true}),
        )?;
        Ok(reply["result"]["value"].clone())
    }

    fn host(&mut self) -> Result<String, BackendError> {
        let host = self
            .evaluate("location.host || location.protocol.replace(':', '')")
            .map_err(|_| BackendError::Unavailable)?;
        Ok(format!(
            "web:{}",
            host.as_str().unwrap_or("unknown").to_lowercase()
        ))
    }

    fn object(&mut self, handle: &ElementHandle) -> Result<String, BackendError> {
        let backend_id = mapping::backend_id(handle).ok_or(BackendError::StaleElement)?;
        let reply = self
            .connection
            .call(
                "DOM.resolveNode",
                json!({"backendNodeId": backend_id, "objectGroup": "compuse"}),
            )
            .map_err(|_| BackendError::StaleElement)?;
        reply["object"]["objectId"]
            .as_str()
            .map(str::to_owned)
            .ok_or(BackendError::StaleElement)
    }

    fn call_on(
        &mut self,
        handle: &ElementHandle,
        function: &str,
        arguments: Vec<Value>,
    ) -> Result<Value, BackendError> {
        let object = self.object(handle)?;
        let arguments: Vec<Value> = arguments
            .into_iter()
            .map(|value| json!({"value": value}))
            .collect();
        let reply = self
            .connection
            .call(
                "Runtime.callFunctionOn",
                json!({"functionDeclaration": function, "objectId": object, "arguments": arguments, "returnByValue": true, "userGesture": true, "awaitPromise": true}),
            )
            .map_err(|_| BackendError::Failed);
        let _ = self.connection.call(
            "Runtime.releaseObjectGroup",
            json!({"objectGroup": "compuse"}),
        );
        let reply = reply?;
        if reply.get("exceptionDetails").is_some() {
            return Err(BackendError::Failed);
        }
        Ok(reply["result"]["value"].clone())
    }

    fn field_kind(&mut self, backend_id: i64) -> FieldKind {
        let handle = mapping::handle_for(backend_id);
        match self.call_on(&handle, FIELD_KIND, vec![]) {
            Ok(Value::String(kind)) if kind.is_empty() => FieldKind::Plain,
            Ok(Value::String(kind)) if kind.starts_with("cc-") => FieldKind::Card(kind),
            _ => FieldKind::Password,
        }
    }

    fn send_keys(&mut self, chord: &compuse_agent::KeyChord) -> Result<(), BackendError> {
        for event in keys::events(chord) {
            self.connection
                .call("Input.dispatchKeyEvent", event)
                .map_err(|_| BackendError::Failed)?;
        }
        Ok(())
    }
}

impl Backend for BrowserBackend {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        let application = self.host()?;
        let tree = self
            .connection
            .call("Accessibility.getFullAXTree", json!({}))
            .map_err(|_| BackendError::Unavailable)?;
        let nodes: Vec<BrowserNode> = tree["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(BrowserNode::parse)
            .collect();
        let ordered = mapping::document_order(&nodes);
        let parents: HashMap<&str, &str> = nodes
            .iter()
            .filter_map(|node| {
                node.parent
                    .as_deref()
                    .map(|parent| (node.id.as_str(), parent))
            })
            .collect();
        let mut elements = Vec::with_capacity(ordered.len());
        let mut names: HashMap<&str, &str> = HashMap::new();
        let mut sealed: HashSet<&str> = HashSet::new();
        for (node, depth) in ordered {
            if mapping::has_sealed_ancestor(&node.id, &parents, &sealed) {
                continue;
            }
            if node.role == "StaticText"
                && node
                    .parent
                    .as_deref()
                    .and_then(|parent| names.get(parent))
                    .is_some_and(|name| *name == node.name)
            {
                continue;
            }
            names.insert(&node.id, &node.name);
            let kind = match node.backend_id {
                Some(id) if node.editable => self.field_kind(id),
                _ => FieldKind::Plain,
            };
            let password = matches!(kind, FieldKind::Password);
            if password || mapping::is_text_field(node) {
                sealed.insert(&node.id);
            }
            if let Some(mut element) = node_to_element(node, depth, password) {
                if let FieldKind::Card(token) = kind {
                    element.automation_id = Some(token);
                    element.value = None;
                }
                elements.push(element);
            }
        }
        Ok(RawSnapshot {
            application,
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        if let Command::Key(chord) = command {
            return self.send_keys(chord);
        }
        let handle = target.ok_or(BackendError::StaleElement)?;
        let result = match command {
            Command::Invoke
            | Command::Toggle
            | Command::Select
            | Command::Expand
            | Command::Collapse => self.call_on(handle, CLICK, vec![])?,
            Command::SetValue(text) => self.call_on(handle, SET_VALUE, vec![json!(text)])?,
            Command::Scroll(direction) => {
                let (dx, dy) = match direction {
                    Direction::Up => (0, -SCROLL_PIXELS),
                    Direction::Down => (0, SCROLL_PIXELS),
                    Direction::Left => (-SCROLL_PIXELS, 0),
                    Direction::Right => (SCROLL_PIXELS, 0),
                };
                self.call_on(handle, SCROLL, vec![json!(dx), json!(dy)])?
            }
            Command::Focus | Command::ScrollIntoView => {
                let backend_id = mapping::backend_id(handle).ok_or(BackendError::StaleElement)?;
                let method = if *command == Command::Focus {
                    "DOM.focus"
                } else {
                    "DOM.scrollIntoViewIfNeeded"
                };
                self.connection
                    .call(method, json!({"backendNodeId": backend_id}))
                    .map_err(|_| BackendError::StaleElement)?;
                json!("ok")
            }
            Command::Navigate(url) => {
                if compuse_agent::site_of(url).is_none() {
                    return Err(BackendError::Unsupported);
                }
                self.navigate(url).map_err(|_| BackendError::Failed)?;
                json!("ok")
            }
            Command::Key(_) | Command::Tool { .. } => return Err(BackendError::Unsupported),
        };
        if result == json!("password") {
            Err(BackendError::Unsupported)
        } else {
            Ok(())
        }
    }
}
