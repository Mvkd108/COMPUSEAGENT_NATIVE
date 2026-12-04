use std::time::Duration;

use compuse_agent::{
    Capabilities, Capability, ElementHandle, ElementStates, ObservationBudget, Planner,
    PlannerError, RawElement, RawSnapshot, Role, Snapshot, SnapshotId, build_request, plan_schema,
};
use compuse_openai::{OpenAiCompatibleConfig, OpenAiCompatiblePlanner, OutputMode, TokenField};
use compuse_testkit::{MockServer, header, reply};
use serde_json::{Value, json};

const PLAN: &str = r#"{"snapshot":"s1","status":"done","actions":[]}"#;

fn completion(content: Value, finish_reason: &str) -> String {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "choices": [{"index": 0, "message": {"role": "assistant", "content": content, "refusal": null}, "finish_reason": finish_reason}],
        "usage": {"prompt_tokens": 900, "completion_tokens": 30, "prompt_tokens_details": {"cached_tokens": 600}}
    })
    .to_string()
}

fn snapshot() -> Snapshot {
    let element = RawElement {
        handle: ElementHandle::new(vec![1]),
        depth: 0,
        role: Role::Button,
        name: "OK".to_owned(),
        value: None,
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::of(&[Capability::Invoke]),
        bounds: Default::default(),
        automation_id: None,
    };
    Snapshot::build(
        SnapshotId(1),
        RawSnapshot {
            application: "a.exe".to_owned(),
            elements: vec![element],
        },
        ObservationBudget::default(),
    )
}

fn planner(
    server: &MockServer,
    mut config: OpenAiCompatibleConfig,
    retries: u32,
) -> OpenAiCompatiblePlanner {
    config.base_url = format!("{}/v1", server.url);
    config.max_retries = retries;
    config.use_environment_proxy = false;
    config.request_timeout = Duration::from_millis(400);
    OpenAiCompatiblePlanner::new(config)
}

#[test]
fn json_schema_mode_sends_strict_schema_and_reports_cached_tokens() {
    let server = MockServer::start(vec![reply(200, vec![], completion(json!(PLAN), "stop"))]);
    let mut planner = planner(
        &server,
        OpenAiCompatibleConfig::openai("sk-secret".to_owned(), "some-model"),
        0,
    );
    let request = build_request("task", &[], &snapshot());
    let result = planner.plan(&request).unwrap();
    assert_eq!(result.text, PLAN);
    let usage = result.usage.unwrap();
    assert_eq!(
        (usage.input, usage.cache_read, usage.output),
        (300, 600, 30)
    );
    let recorded = server.finish();
    assert!(recorded[0].head.starts_with("POST /v1/chat/completions "));
    assert_eq!(
        header(&recorded[0], "authorization"),
        Some("Bearer sk-secret")
    );
    let body: Value = serde_json::from_str(&recorded[0].body).unwrap();
    assert_eq!(body["model"], "some-model");
    assert_eq!(
        body["messages"][0],
        json!({"role": "system", "content": compuse_agent::PLANNER_CONTRACT})
    );
    assert_eq!(body["messages"][1]["content"], request.text);
    assert_eq!(body["response_format"]["type"], "json_schema");
    assert_eq!(body["response_format"]["json_schema"]["strict"], true);
    assert_eq!(
        body["response_format"]["json_schema"]["schema"],
        plan_schema()
    );
    assert_eq!(body["max_completion_tokens"], 16000);
    assert!(body.get("max_tokens").is_none());
}

#[test]
fn deepseek_preset_uses_json_mode_with_the_word_json_and_max_tokens() {
    let server = MockServer::start(vec![reply(200, vec![], completion(json!(PLAN), "stop"))]);
    let config = OpenAiCompatibleConfig::deepseek("k".to_owned(), "deepseek-flash");
    assert_eq!(
        (config.output, config.token_field),
        (OutputMode::JsonObject, TokenField::MaxTokens)
    );
    let mut planner = planner(&server, config, 0);
    planner
        .plan(&build_request("task", &[], &snapshot()))
        .unwrap();
    let body: Value = serde_json::from_str(&server.finish()[0].body).unwrap();
    assert_eq!(body["response_format"], json!({"type": "json_object"}));
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("json")
    );
    assert_eq!(body["max_tokens"], 16000);
    assert!(body.get("max_completion_tokens").is_none());
}

#[test]
fn local_servers_need_no_key() {
    let server = MockServer::start(vec![reply(200, vec![], completion(json!(PLAN), "stop"))]);
    let mut planner = planner(&server, OpenAiCompatibleConfig::vllm("unused", "qwen"), 0);
    planner
        .plan(&build_request("task", &[], &snapshot()))
        .unwrap();
    assert_eq!(header(&server.finish()[0], "authorization"), None);
}

#[test]
fn blank_content_is_retried_then_succeeds() {
    let server = MockServer::start(vec![
        reply(200, vec![], completion(json!("   "), "stop")),
        reply(200, vec![], completion(json!(PLAN), "stop")),
    ]);
    let mut planner = planner(
        &server,
        OpenAiCompatibleConfig::deepseek("k".to_owned(), "deepseek-flash"),
        1,
    );
    assert_eq!(
        planner
            .plan(&build_request("task", &[], &snapshot()))
            .unwrap()
            .text,
        PLAN
    );
    assert_eq!(server.finish().len(), 2);
}

#[test]
fn refusals_filters_and_truncation_map_to_errors() {
    let refusal = json!({"choices": [{"message": {"role": "assistant", "content": null, "refusal": "I can't help."}, "finish_reason": "stop"}]}).to_string();
    let server = MockServer::start(vec![
        reply(200, vec![], refusal),
        reply(200, vec![], completion(json!("{"), "length")),
        reply(200, vec![], completion(json!(""), "content_filter")),
    ]);
    let mut planner = planner(
        &server,
        OpenAiCompatibleConfig::openai("k".to_owned(), "m"),
        0,
    );
    let request = build_request("task", &[], &snapshot());
    assert_eq!(planner.plan(&request), Err(PlannerError::Refused));
    assert_eq!(planner.plan(&request), Err(PlannerError::Truncated));
    assert_eq!(planner.plan(&request), Err(PlannerError::Refused));
    server.finish();
}

#[test]
fn rate_limits_retry_and_client_errors_do_not() {
    let server = MockServer::start(vec![
        reply(429, vec![("retry-after", "0")], "{}"),
        reply(200, vec![], completion(json!(PLAN), "stop")),
        reply(401, vec![], "{}"),
    ]);
    let mut planner = planner(
        &server,
        OpenAiCompatibleConfig::openai("k".to_owned(), "m"),
        2,
    );
    let request = build_request("task", &[], &snapshot());
    assert!(planner.plan(&request).is_ok());
    assert_eq!(planner.plan(&request), Err(PlannerError::Rejected));
    assert_eq!(server.finish().len(), 3);
}

#[test]
fn keys_are_redacted_in_debug_output() {
    let debug = format!(
        "{:?}",
        OpenAiCompatibleConfig::openai("sk-very-secret".to_owned(), "m")
    );
    assert!(!debug.contains("very-secret"));
}

#[test]
fn presets_point_at_documented_endpoints() {
    assert_eq!(
        OpenAiCompatibleConfig::deepseek("k".to_owned(), "m").base_url,
        "https://api.deepseek.com"
    );
    assert_eq!(
        OpenAiCompatibleConfig::ollama("m").base_url,
        "http://localhost:11434/v1"
    );
    assert_eq!(
        OpenAiCompatibleConfig::openai("k".to_owned(), "m").base_url,
        "https://api.openai.com/v1"
    );
}

#[test]
fn conversations_send_earlier_turns_in_order() {
    let planner =
        OpenAiCompatiblePlanner::new(OpenAiCompatibleConfig::openai("k".to_owned(), "some-model"));
    let mut request = build_request("task", &[], &snapshot());
    request.earlier.push(compuse_agent::Exchange {
        request: "first".to_owned(),
        reply: "{}".to_owned(),
    });
    request.text = "second".to_owned();
    let body = planner.request_body(&request);
    let roles: Vec<&str> = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(body["messages"][1]["content"], "first");
}
