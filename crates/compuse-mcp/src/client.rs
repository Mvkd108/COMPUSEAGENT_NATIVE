use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::{Approved, CallOutcome, McpError, Tool, Transport};

pub const LATEST_VERSION: &str = "2026-07-28";
pub const LEGACY_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

const UNSUPPORTED_VERSION: i64 = -32022;
const METHOD_NOT_FOUND: i64 = -32601;
const MAX_PAGES: usize = 64;
const MAX_TOOLS: usize = 4096;
const MAX_SKIPPED_MESSAGES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Implementation {
    pub name: String,
    pub version: String,
}

impl Implementation {
    fn to_json(&self) -> Value {
        json!({ "name": self.name, "version": self.version })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Negotiated {
    Stateless(String),
    Legacy(String),
}

pub struct Client<T: Transport> {
    transport: T,
    server: String,
    client_info: Implementation,
    negotiated: Negotiated,
    next_id: u64,
    timeout: Duration,
    instructions: Option<String>,
}

impl<T: Transport> Client<T> {
    pub fn connect(
        transport: T,
        server: &str,
        client_info: Implementation,
        timeout: Duration,
    ) -> Result<Self, McpError> {
        let mut client = Self {
            transport,
            server: server.to_owned(),
            client_info,
            negotiated: Negotiated::Stateless(LATEST_VERSION.to_owned()),
            next_id: 1,
            timeout,
            instructions: None,
        };
        match client.request("server/discover", Map::new()) {
            Ok(result) => {
                let supported = versions(result.get("supportedVersions"));
                client.instructions = result
                    .get("instructions")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                if !supported.iter().any(|version| version == LATEST_VERSION) {
                    client.initialize_legacy(&supported)?;
                }
            }
            Err(McpError::Rpc {
                code: UNSUPPORTED_VERSION,
                data,
                ..
            }) => {
                let supported = versions(data.as_ref().and_then(|data| data.get("supported")));
                client.initialize_legacy(&supported)?;
            }
            Err(McpError::Rpc { .. }) => client.initialize_legacy(&[])?,
            Err(error) => return Err(error),
        }
        Ok(client)
    }

    pub fn into_transport(self) -> T {
        self.transport
    }

    pub fn negotiated(&self) -> &Negotiated {
        &self.negotiated
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    pub fn instructions(&self) -> Option<&str> {
        self.instructions.as_deref()
    }

    fn initialize_legacy(&mut self, supported: &[String]) -> Result<(), McpError> {
        if !supported.is_empty()
            && !supported
                .iter()
                .any(|version| LEGACY_VERSIONS.contains(&version.as_str()))
        {
            return Err(McpError::NoCommonVersion(supported.to_vec()));
        }
        self.negotiated = Negotiated::Legacy(LEGACY_VERSIONS[0].to_owned());
        let mut params = Map::new();
        params.insert("protocolVersion".to_owned(), json!(LEGACY_VERSIONS[0]));
        params.insert("capabilities".to_owned(), json!({}));
        params.insert("clientInfo".to_owned(), self.client_info.to_json());
        let result = self.request("initialize", params)?;
        let chosen = result
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if !LEGACY_VERSIONS.contains(&chosen.as_str()) {
            return Err(McpError::NoCommonVersion(vec![chosen]));
        }
        self.instructions = result
            .get("instructions")
            .and_then(Value::as_str)
            .map(str::to_owned);
        self.negotiated = Negotiated::Legacy(chosen);
        self.transport.send(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized",
        }))
    }

    pub fn list_tools(&mut self) -> Result<Vec<Tool>, McpError> {
        let mut tools = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut params = Map::new();
            if let Some(cursor) = cursor.take() {
                params.insert("cursor".to_owned(), Value::String(cursor));
            }
            let result = self.request("tools/list", params)?;
            for entry in result
                .get("tools")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    McpError::Protocol("tools/list returned no tools array".to_owned())
                })?
            {
                tools.push(Tool::from_json(&self.server, entry)?);
                if tools.len() > MAX_TOOLS {
                    return Err(McpError::Protocol(
                        "the server listed too many tools".to_owned(),
                    ));
                }
            }
            match result.get("nextCursor").and_then(Value::as_str) {
                Some(next) if !next.is_empty() => cursor = Some(next.to_owned()),
                _ => return Ok(tools),
            }
        }
        Err(McpError::Protocol(
            "tools/list did not finish paging".to_owned(),
        ))
    }

    pub fn call_tool(&mut self, call: &Approved) -> Result<CallOutcome, McpError> {
        if call.server != self.server {
            return Err(McpError::Protocol(format!(
                "the approved call is for server {}, not {}",
                call.server, self.server
            )));
        }
        let mut params = Map::new();
        params.insert("name".to_owned(), Value::String(call.tool.clone()));
        params.insert("arguments".to_owned(), call.arguments.clone());
        let result = self.request("tools/call", params)?;
        Ok(CallOutcome::from_result(&self.server, &call.tool, &result))
    }

    fn meta(&self) -> Option<Value> {
        match &self.negotiated {
            Negotiated::Stateless(version) => Some(json!({
                "io.modelcontextprotocol/protocolVersion": version,
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": self.client_info.to_json(),
            })),
            Negotiated::Legacy(_) => None,
        }
    }

    fn request(&mut self, method: &str, mut params: Map<String, Value>) -> Result<Value, McpError> {
        let id = self.next_id;
        self.next_id += 1;
        if let Some(meta) = self.meta() {
            params.insert("_meta".to_owned(), meta);
        }
        self.transport.send(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))?;
        let deadline = Instant::now() + self.timeout;
        for _ in 0..MAX_SKIPPED_MESSAGES {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(McpError::Timeout);
            }
            let message = self.transport.receive(remaining)?;
            if let Some(method) = message.get("method").and_then(Value::as_str) {
                if let Some(request_id) = message.get("id") {
                    self.answer_server_request(method, request_id.clone())?;
                }
                continue;
            }
            if message.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(McpError::Rpc {
                    code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .chars()
                        .take(200)
                        .collect(),
                    data: error.get("data").cloned(),
                });
            }
            return message
                .get("result")
                .filter(|result| result.is_object())
                .cloned()
                .ok_or_else(|| McpError::Protocol(format!("{method} returned no result object")));
        }
        Err(McpError::Protocol("too many unrelated messages".to_owned()))
    }

    fn answer_server_request(&mut self, method: &str, id: Value) -> Result<(), McpError> {
        let reply = if method == "ping" {
            json!({ "jsonrpc": "2.0", "id": id, "result": {} })
        } else {
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": METHOD_NOT_FOUND, "message": "not supported by this client" },
            })
        };
        self.transport.send(&reply)
    }
}

fn versions(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
