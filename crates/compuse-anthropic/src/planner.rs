use std::time::Duration;

use compuse_agent::{Planner, PlannerError, PlannerReply, PlannerRequest, TokenUsage, plan_schema};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config::{AnthropicConfig, Credential, ProxySetting};
use crate::{API_VERSION, FALLBACK_BETA, SERVER_FALLBACK_MODELS};

const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
const RETRYABLE_STATUSES: [u16; 7] = [408, 429, 500, 502, 503, 504, 529];
const INITIAL_BACKOFF: Duration = Duration::from_millis(500);

pub struct AnthropicPlanner {
    config: AnthropicConfig,
    agent: ureq::Agent,
    endpoint: String,
    schema: Value,
    sends_fallbacks: bool,
}

enum Attempt {
    Finished(Result<PlannerReply, PlannerError>),
    Retry(PlannerError, Option<Duration>),
}

#[derive(Deserialize)]
struct MessageResponse {
    stop_reason: Option<String>,
    #[serde(default)]
    content: Vec<ContentBlock>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: Option<u64>,
    #[serde(default)]
    cache_creation_input_tokens: Option<u64>,
}

impl AnthropicPlanner {
    pub fn new(config: AnthropicConfig) -> Self {
        let mut builder = ureq::Agent::config_builder()
            .timeout_global(Some(config.request_timeout))
            .http_status_as_error(false);
        if config.proxy == ProxySetting::Disabled {
            builder = builder.proxy(None);
        }
        let agent: ureq::Agent = builder.build().into();
        let endpoint = format!("{}/v1/messages", config.base_url.trim_end_matches('/'));
        let sends_fallbacks =
            config.server_fallbacks && SERVER_FALLBACK_MODELS.contains(&config.model.as_str());
        Self {
            config,
            agent,
            endpoint,
            schema: plan_schema(),
            sends_fallbacks,
        }
    }

    pub fn config(&self) -> &AnthropicConfig {
        &self.config
    }

    pub fn request_body(&self, request: &PlannerRequest) -> Value {
        let mut body = json!({
            "model": self.config.model,
            "max_tokens": self.config.max_tokens,
            "system": [{"type": "text", "text": request.system}],
            "messages": conversation(request),
            "output_config": {
                "effort": self.config.effort.as_str(),
                "format": {"type": "json_schema", "schema": self.schema},
            },
        });
        if self.sends_fallbacks {
            body["fallbacks"] = json!("default");
        }
        if !request.earlier.is_empty() {
            body["cache_control"] = json!({"type": "ephemeral"});
        }
        body
    }

    fn attempt(&self, body: &str) -> Attempt {
        let mut call = self
            .agent
            .post(&self.endpoint)
            .header("content-type", "application/json")
            .header("anthropic-version", API_VERSION);
        call = match &self.config.credential {
            Credential::ApiKey(key) => call.header("x-api-key", key),
            Credential::BearerToken(token) => {
                call.header("authorization", format!("Bearer {token}"))
            }
        };
        if self.sends_fallbacks {
            call = call.header("anthropic-beta", FALLBACK_BETA);
        }
        let mut response = match call.send(body) {
            Ok(response) => response,
            Err(ureq::Error::Timeout(_)) => return Attempt::Retry(PlannerError::Timeout, None),
            Err(_) => return Attempt::Retry(PlannerError::Unavailable, None),
        };
        let status = response.status().as_u16();
        let retry_after = response
            .headers()
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(Duration::from_secs);
        let text = match response
            .body_mut()
            .with_config()
            .limit(MAX_RESPONSE_BYTES)
            .read_to_string()
        {
            Ok(text) => text,
            Err(ureq::Error::Timeout(_)) => {
                return Attempt::Retry(PlannerError::Timeout, retry_after);
            }
            Err(_) => return Attempt::Retry(PlannerError::Unavailable, retry_after),
        };
        match status {
            200 => Attempt::Finished(parse_success(&text)),
            408 => Attempt::Retry(PlannerError::Timeout, retry_after),
            status if RETRYABLE_STATUSES.contains(&status) => {
                Attempt::Retry(PlannerError::Unavailable, retry_after)
            }
            _ => Attempt::Finished(Err(PlannerError::Rejected)),
        }
    }

    fn backoff(&self, attempt: u32, retry_after: Option<Duration>) -> Duration {
        let exponential = INITIAL_BACKOFF.saturating_mul(2u32.saturating_pow(attempt));
        retry_after
            .unwrap_or(exponential)
            .min(self.config.max_retry_wait)
    }
}

fn parse_success(text: &str) -> Result<PlannerReply, PlannerError> {
    let response: MessageResponse =
        serde_json::from_str(text).map_err(|_| PlannerError::Unavailable)?;
    match response.stop_reason.as_deref() {
        Some("refusal") => return Err(PlannerError::Refused),
        Some("max_tokens") => return Err(PlannerError::Truncated),
        _ => {}
    }
    let text = response
        .content
        .into_iter()
        .filter(|block| block.kind == "text")
        .filter_map(|block| block.text)
        .collect::<String>();
    let usage = response.usage.map(|usage| TokenUsage {
        input: usage.input_tokens,
        output: usage.output_tokens,
        cache_read: usage.cache_read_input_tokens.unwrap_or(0),
        cache_creation: usage.cache_creation_input_tokens.unwrap_or(0),
    });
    Ok(PlannerReply { text, usage })
}

impl Planner for AnthropicPlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let body = self.request_body(request).to_string();
        let mut retries = 0;
        loop {
            match self.attempt(&body) {
                Attempt::Finished(result) => return result,
                Attempt::Retry(error, _) if retries >= self.config.max_retries => {
                    return Err(error);
                }
                Attempt::Retry(_, retry_after) => {
                    std::thread::sleep(self.backoff(retries, retry_after));
                    retries += 1;
                }
            }
        }
    }
}

fn conversation(request: &PlannerRequest) -> Value {
    let mut messages: Vec<Value> = Vec::with_capacity(request.earlier.len() * 2 + 1);
    for exchange in &request.earlier {
        messages.push(json!({"role": "user", "content": exchange.request}));
        messages.push(json!({"role": "assistant", "content": exchange.reply}));
    }
    messages.push(json!({"role": "user", "content": request.text}));
    Value::Array(messages)
}
