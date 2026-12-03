use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use compuse_agent::{
    Backend, BackendError, Capabilities, Capability, Command, ElementHandle, ElementStates,
    ObservationBudget, Planner, PlannerError, Policy, RawElement, RawSnapshot, Role, Snapshot,
    SnapshotId, build_request, parse_plan,
};
use compuse_anthropic::{AnthropicConfig, AnthropicPlanner, Credential, ProxySetting, plan_schema};
use serde_json::{Value, json};

type Headers = Vec<(&'static str, &'static str)>;

struct Reply {
    status: u16,
    headers: Headers,
    body: String,
}

fn reply(status: u16, headers: Headers, body: impl Into<String>) -> Reply {
    Reply {
        status,
        headers,
        body: body.into(),
    }
}

struct Recorded {
    head: String,
    body: String,
}

struct MockServer {
    url: String,
    requests: Arc<Mutex<Vec<Recorded>>>,
    worker: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start(responses: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let worker = std::thread::spawn(move || {
            for Reply {
                status,
                headers,
                body,
            } in responses
            {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                let length = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|value| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                let mut request_body = vec![0; length];
                reader.read_exact(&mut request_body).unwrap();
                log.lock().unwrap().push(Recorded {
                    head,
                    body: String::from_utf8(request_body).unwrap(),
                });
                if status == 0 {
                    std::thread::sleep(Duration::from_millis(800));
                    continue;
                }
                let mut writer = stream;
                let extra: String = headers
                    .iter()
                    .map(|(name, value)| format!("{name}: {value}\r\n"))
                    .collect();
                let response = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{extra}\r\n{body}",
                    body.len()
                );
                writer.write_all(response.as_bytes()).unwrap();
            }
        });
        Self {
            url,
            requests,
            worker: Some(worker),
        }
    }

    fn finish(mut self) -> Vec<Recorded> {
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
        std::mem::take(&mut *self.requests.lock().unwrap())
    }
}

fn success(text: &str, stop_reason: &str) -> String {
    json!({
        "id": "msg_test",
        "type": "message",
        "role": "assistant",
        "model": "claude-opus-5-5",
        "content": [{"type": "thinking", "thinking": ""}, {"type": "text", "text": text}],
        "stop_reason": stop_reason,
        "usage": {"input_tokens": 1200, "output_tokens": 40, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 0}
    })
    .to_string()
}

fn planner(
    server: &MockServer,
    credential: Credential,
    model: &str,
    retries: u32,
) -> AnthropicPlanner {
    let mut config = AnthropicConfig::new(credential);
    config.base_url = server.url.clone();
    config.model = model.to_owned();
    config.max_retries = retries;
    config.proxy = ProxySetting::Disabled;
    config.request_timeout = Duration::from_millis(400);
    AnthropicPlanner::new(config)
}

fn sample_snapshot() -> Snapshot {
    let element = RawElement {
        handle: ElementHandle::new(vec![1]),
        depth: 0,
        role: Role::Button,
        name: "Search".to_owned(),
        value: None,
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(&[Capability::Invoke]),
        bounds: Default::default(),
        automation_id: None,
    };
    Snapshot::build(
        SnapshotId(3),
        RawSnapshot {
            application: "notes.exe".to_owned(),
            elements: vec![element],
        },
        ObservationBudget::default(),
    )
}

fn header<'a>(recorded: &'a Recorded, name: &str) -> Option<&'a str> {
    recorded.head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

const PLAN: &str =
    r#"{"snapshot":"s3","status":"continue","actions":[{"do":"invoke","ref":"e1"}]}"#;

#[test]
fn request_has_documented_headers_body_and_returns_text_with_usage() {
    let server = MockServer::start(vec![reply(200, vec![], success(PLAN, "end_turn"))]);
    let mut planner = planner(
        &server,
        Credential::ApiKey("sk-test-secret".to_owned()),
        "claude-opus-5-5",
        0,
    );
    let request = build_request("Search for rust", &[], &sample_snapshot());
    let reply = planner.plan(&request).unwrap();
    assert_eq!(reply.text, PLAN);
    let usage = reply.usage.unwrap();
    assert_eq!(
        (
            usage.input,
            usage.output,
            usage.cache_read,
            usage.cache_creation
        ),
        (1200, 40, 0, 0)
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 1);
    let recorded = &requests[0];
    assert!(recorded.head.starts_with("POST /v1/messages "));
    assert_eq!(header(recorded, "anthropic-version"), Some("2026-10-21"));
    assert_eq!(header(recorded, "x-api-key"), Some("sk-test-secret"));
    assert_eq!(header(recorded, "authorization"), None);
    assert_eq!(
        header(recorded, "anthropic-beta"),
        Some("server-side-fallback-2026-07-01")
    );
    assert_eq!(header(recorded, "content-type"), Some("application/json"));
    let body: Value = serde_json::from_str(&recorded.body).unwrap();
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["max_tokens"], 16000);
    assert_eq!(body["system"][0]["type"], "text");
    assert_eq!(body["system"][0]["text"], compuse_agent::PLANNER_CONTRACT);
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(body["messages"][0]["content"], request.text);
    assert_eq!(body["output_config"]["effort"], "medium");
    assert_eq!(body["output_config"]["format"]["type"], "json_schema");
    assert_eq!(body["output_config"]["format"]["schema"], plan_schema());
    assert_eq!(body["fallbacks"], "default");
    for absent in [
        "thinking",
        "temperature",
        "top_p",
        "top_k",
        "cache_control",
        "tools",
        "tool_choice",
    ] {
        assert!(body.get(absent).is_none(), "{absent}");
    }
}

#[test]
fn bearer_tokens_use_the_authorization_header() {
    let server = MockServer::start(vec![reply(200, vec![], success(PLAN, "end_turn"))]);
    let mut planner = planner(
        &server,
        Credential::BearerToken("oauth-token".to_owned()),
        "claude-opus-5-5",
        0,
    );
    planner
        .plan(&build_request("t", &[], &sample_snapshot()))
        .unwrap();
    let requests = server.finish();
    assert_eq!(
        header(&requests[0], "authorization"),
        Some("Bearer oauth-token")
    );
    assert_eq!(header(&requests[0], "x-api-key"), None);
}

#[test]
fn models_without_server_fallbacks_omit_the_field_and_header() {
    let server = MockServer::start(vec![reply(200, vec![], success(PLAN, "end_turn"))]);
    let mut planner = planner(
        &server,
        Credential::ApiKey("k".to_owned()),
        "claude-haiku-5-5",
        0,
    );
    planner
        .plan(&build_request("t", &[], &sample_snapshot()))
        .unwrap();
    let requests = server.finish();
    assert_eq!(header(&requests[0], "anthropic-beta"), None);
    let body: Value = serde_json::from_str(&requests[0].body).unwrap();
    assert!(body.get("fallbacks").is_none());
    assert_eq!(body["model"], "claude-haiku-5-5");
}

#[test]
fn overloaded_responses_are_retried_honoring_retry_after() {
    let server = MockServer::start(vec![
        reply(
            529,
            vec![("retry-after", "0")],
            r#"{"type":"error","error":{"type":"overloaded_error","message":"x"}}"#,
        ),
        reply(
            429,
            vec![("retry-after", "0")],
            r#"{"type":"error","error":{"type":"rate_limit_error","message":"x"}}"#,
        ),
        reply(200, vec![], success(PLAN, "end_turn")),
    ]);
    let mut planner = planner(
        &server,
        Credential::ApiKey("k".to_owned()),
        "claude-opus-5-5",
        2,
    );
    assert_eq!(
        planner
            .plan(&build_request("t", &[], &sample_snapshot()))
            .unwrap()
            .text,
        PLAN
    );
    let requests = server.finish();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[0].body, requests[2].body);
}

#[test]
fn retries_stop_at_the_limit() {
    let overloaded = || reply(529, vec![("retry-after", "0")], r#"{"type":"error"}"#);
    let server = MockServer::start(vec![overloaded(), overloaded(), overloaded()]);
    let mut planner = planner(
        &server,
        Credential::ApiKey("k".to_owned()),
        "claude-opus-5-5",
        2,
    );
    assert_eq!(
        planner.plan(&build_request("t", &[], &sample_snapshot())),
        Err(PlannerError::Unavailable)
    );
    assert_eq!(server.finish().len(), 3);
}

#[test]
fn client_errors_are_rejected_without_retrying() {
    for status in [400, 401, 403, 404, 413] {
        let server = MockServer::start(vec![reply(
            status,
            vec![],
            r#"{"type":"error","error":{"type":"x","message":"echo of request"}}"#,
        )]);
        let mut planner = planner(
            &server,
            Credential::ApiKey("k".to_owned()),
            "claude-opus-5-5",
            2,
        );
        assert_eq!(
            planner.plan(&build_request("t", &[], &sample_snapshot())),
            Err(PlannerError::Rejected),
            "{status}"
        );
        assert_eq!(server.finish().len(), 1, "{status}");
    }
}

#[test]
fn refusals_and_truncation_are_reported() {
    let server = MockServer::start(vec![
        reply(200, vec![], success("", "refusal")),
        reply(200, vec![], success("{\"snapshot\":", "max_tokens")),
    ]);
    let mut planner = planner(
        &server,
        Credential::ApiKey("k".to_owned()),
        "claude-opus-5-5",
        0,
    );
    assert_eq!(
        planner.plan(&build_request("t", &[], &sample_snapshot())),
        Err(PlannerError::Refused)
    );
    assert_eq!(
        planner.plan(&build_request("t", &[], &sample_snapshot())),
        Err(PlannerError::Truncated)
    );
    server.finish();
}

#[test]
fn slow_responses_time_out() {
    let server = MockServer::start(vec![reply(0, vec![], String::new())]);
    let mut planner = planner(
        &server,
        Credential::ApiKey("k".to_owned()),
        "claude-opus-5-5",
        0,
    );
    assert_eq!(
        planner.plan(&build_request("t", &[], &sample_snapshot())),
        Err(PlannerError::Timeout)
    );
    server.finish();
}

#[test]
fn unreachable_endpoint_is_unavailable() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let mut config = AnthropicConfig::new(Credential::ApiKey("k".to_owned()));
    config.base_url = url;
    config.max_retries = 0;
    config.proxy = ProxySetting::Disabled;
    let mut planner = AnthropicPlanner::new(config);
    assert_eq!(
        planner.plan(&build_request("t", &[], &sample_snapshot())),
        Err(PlannerError::Unavailable)
    );
}

#[test]
fn credentials_never_appear_in_debug_output() {
    let config = AnthropicConfig::new(Credential::ApiKey("sk-ant-very-secret".to_owned()));
    let debug = format!("{config:?}");
    assert!(!debug.contains("very-secret"));
    assert!(debug.contains("[redacted]"));
}

fn every_object_forbids_additional_properties(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            let is_object_schema = map.get("type") == Some(&json!("object"));
            (!is_object_schema || map.get("additionalProperties") == Some(&json!(false)))
                && map.values().all(every_object_forbids_additional_properties)
        }
        Value::Array(items) => items.iter().all(every_object_forbids_additional_properties),
        _ => true,
    }
}

#[test]
fn schema_follows_documented_structured_output_rules() {
    let schema = plan_schema();
    assert!(every_object_forbids_additional_properties(&schema));
    let text = schema.to_string();
    for unsupported in [
        "minimum",
        "maximum",
        "minLength",
        "maxLength",
        "minItems",
        "maxItems",
        "pattern",
        "$ref",
    ] {
        assert!(
            !text.contains(&format!("\"{unsupported}\"")),
            "{unsupported}"
        );
    }
}

#[test]
fn every_action_shape_in_the_schema_is_accepted_by_the_engine_parser() {
    struct Elements;
    impl Backend for Elements {
        fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
            let element = RawElement {
                handle: ElementHandle::new(vec![1]),
                depth: 0,
                role: Role::Edit,
                name: "Field".to_owned(),
                value: None,
                is_password: false,
                states: ElementStates::default(),
                capabilities: Capabilities::of(&Capability::ALL),
                bounds: Default::default(),
                automation_id: None,
            };
            Ok(RawSnapshot {
                application: "notes.exe".to_owned(),
                elements: vec![element],
            })
        }
        fn perform(&mut self, _: Option<&ElementHandle>, _: &Command) -> Result<(), BackendError> {
            Ok(())
        }
    }
    let snapshot = Snapshot::build(
        SnapshotId(1),
        Elements.snapshot().unwrap(),
        ObservationBudget::default(),
    );
    let policy = Policy::new(["notes.exe"]);
    let variants = plan_schema()["properties"]["actions"]["items"]["anyOf"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(variants.len(), 4);
    let samples = [
        r#"{"do":"invoke","ref":"e1"}"#,
        r#"{"do":"scroll_into_view","ref":"e1"}"#,
        r#"{"do":"set_value","ref":"e1","text":"hello"}"#,
        r#"{"do":"scroll","ref":"e1","direction":"up"}"#,
        r#"{"do":"key","keys":"ctrl+l"}"#,
    ];
    for sample in samples {
        let reply = format!(r#"{{"snapshot":"s1","status":"continue","actions":[{sample}]}}"#);
        assert!(parse_plan(&reply, &snapshot, &policy).is_ok(), "{sample}");
        let action: Value = serde_json::from_str(sample).unwrap();
        let kind = &action["do"];
        let matching = variants
            .iter()
            .filter(|variant| {
                let allowed = &variant["properties"]["do"];
                allowed["const"] == *kind
                    || allowed["enum"]
                        .as_array()
                        .is_some_and(|values| values.contains(kind))
            })
            .count();
        assert_eq!(matching, 1, "{sample}");
    }
}
