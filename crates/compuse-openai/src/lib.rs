use std::fmt;
use std::time::Duration;

use compuse_agent::{Planner, PlannerError, PlannerReply, PlannerRequest, TokenUsage, plan_schema};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
const RETRYABLE_STATUSES: [u16; 7] = [408, 429, 500, 502, 503, 504, 529];
const INITIAL_BACKOFF: Duration = Duration::from_millis(500);
const JSON_MODE_REMINDER: &str = "\nRespond with json only.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputMode {
    JsonSchema,
    JsonObject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenField {
    MaxCompletionTokens,
    MaxTokens,
}

#[derive(Clone, PartialEq, Eq)]
pub struct OpenAiCompatibleConfig {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub output: OutputMode,
    pub token_field: TokenField,
    pub max_tokens: u32,
    pub request_timeout: Duration,
    pub max_retries: u32,
    pub max_retry_wait: Duration,
    pub use_environment_proxy: bool,
    pub reasoning_effort: Option<String>,
}

impl fmt::Debug for OpenAiCompatibleConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OpenAiCompatibleConfig")
            .field("base_url", &self.base_url)
            .field("api_key", &self.api_key.as_ref().map(|_| "[redacted]"))
            .field("model", &self.model)
            .field("output", &self.output)
            .field("token_field", &self.token_field)
            .field("max_tokens", &self.max_tokens)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatibleConfig {
    pub fn new(
        base_url: impl Into<String>,
        api_key: Option<String>,
        model: impl Into<String>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            api_key,
            model: model.into(),
            output: OutputMode::JsonSchema,
            token_field: TokenField::MaxCompletionTokens,
            max_tokens: 16_000,
            request_timeout: Duration::from_secs(120),
            max_retries: 2,
            max_retry_wait: Duration::from_secs(20),
            use_environment_proxy: true,
            reasoning_effort: None,
        }
    }

    pub fn openai(api_key: String, model: impl Into<String>) -> Self {
        Self::new("https://api.openai.com/v1", Some(api_key), model)
    }

    pub fn deepseek(api_key: String, model: impl Into<String>) -> Self {
        Self {
            output: OutputMode::JsonObject,
            token_field: TokenField::MaxTokens,
            ..Self::new("https://api.deepseek.com", Some(api_key), model)
        }
    }

    pub fn fireworks(api_key: String, model: impl Into<String>) -> Self {
        Self {
            output: OutputMode::JsonObject,
            token_field: TokenField::MaxTokens,
            reasoning_effort: Some("none".to_owned()),
            ..Self::new(
                "https://api.fireworks.ai/inference/v1",
                Some(api_key),
                model,
            )
        }
    }

    pub fn vllm(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            token_field: TokenField::MaxTokens,
            ..Self::new(base_url, None, model)
        }
    }

    pub fn ollama(model: impl Into<String>) -> Self {
        Self {
            output: OutputMode::JsonObject,
            token_field: TokenField::MaxTokens,
            ..Self::new(
                "http://localhost:11434/v1",
                Some("ollama".to_owned()),
                model,
            )
        }
    }
}

pub struct OpenAiCompatiblePlanner {
    config: OpenAiCompatibleConfig,
    agent: ureq::Agent,
    endpoint: String,
    schema: Value,
}

enum Attempt {
    Finished(Result<PlannerReply, PlannerError>),
    Retry(PlannerError, Option<Duration>),
}

#[derive(Deserialize)]
struct Completion {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Choice {
    message: Option<Message>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
    refusal: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    prompt_tokens: u64,
    #[serde(default)]
    completion_tokens: u64,
    prompt_tokens_details: Option<PromptDetails>,
}

#[derive(Deserialize)]
struct PromptDetails {
    #[serde(default)]
    cached_tokens: u64,
}

impl OpenAiCompatiblePlanner {
    pub fn new(config: OpenAiCompatibleConfig) -> Self {
        let mut builder = ureq::Agent::config_builder()
            .timeout_global(Some(config.request_timeout))
            .http_status_as_error(false);
        if !config.use_environment_proxy {
            builder = builder.proxy(None);
        }
        let endpoint = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
        Self {
            agent: builder.build().into(),
            endpoint,
            schema: plan_schema(),
            config,
        }
    }

    pub fn config(&self) -> &OpenAiCompatibleConfig {
        &self.config
    }

    pub fn request_body(&self, request: &PlannerRequest) -> Value {
        let (system, response_format) = match self.config.output {
            OutputMode::JsonSchema => (
                request.system.to_owned(),
                json!({"type": "json_schema", "json_schema": {"name": "computer_use_plan", "schema": self.schema, "strict": true}}),
            ),
            OutputMode::JsonObject => (
                format!("{}{JSON_MODE_REMINDER}", request.system),
                json!({"type": "json_object"}),
            ),
        };
        let token_field = match self.config.token_field {
            TokenField::MaxCompletionTokens => "max_completion_tokens",
            TokenField::MaxTokens => "max_tokens",
        };
        let user_content = match &request.image_data_url {
            Some(url) => json!([
                {"type": "text", "text": request.text},
                {"type": "image_url", "image_url": {"url": url}}
            ]),
            None => json!(request.text),
        };
        let mut body = json!({
            "model": self.config.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user_content},
            ],
            "response_format": response_format,
        });
        body[token_field] = json!(self.config.max_tokens);
        if let Some(effort) = &self.config.reasoning_effort {
            body["reasoning_effort"] = json!(effort);
        }
        body
    }

    pub fn vision_request_body(&self, system: &str, question: &str, image_data_url: &str) -> Value {
        let token_field = match self.config.token_field {
            TokenField::MaxCompletionTokens => "max_completion_tokens",
            TokenField::MaxTokens => "max_tokens",
        };
        let mut body = json!({
            "model": self.config.model,
            "messages": [
                {"role": "system", "content": system},
                {
                    "role": "user",
                    "content": [
                        {"type": "text", "text": question},
                        {"type": "image_url", "image_url": {"url": image_data_url}}
                    ]
                }
            ],
        });
        body[token_field] = json!(self.config.max_tokens.min(2048));
        if let Some(effort) = &self.config.reasoning_effort {
            body["reasoning_effort"] = json!(effort);
        }
        body
    }

    pub fn ask_with_image(
        &self,
        system: &str,
        question: &str,
        image_data_url: &str,
    ) -> Result<PlannerReply, PlannerError> {
        let body = self
            .vision_request_body(system, question, image_data_url)
            .to_string();
        self.send_with_retries(&body)
    }

    fn send_with_retries(&self, body: &str) -> Result<PlannerReply, PlannerError> {
        let mut retries = 0;
        loop {
            match self.attempt(body) {
                Attempt::Finished(result) => return result,
                Attempt::Retry(error, _) if retries >= self.config.max_retries => {
                    return Err(error);
                }
                Attempt::Retry(_, retry_after) => {
                    let backoff = INITIAL_BACKOFF.saturating_mul(2u32.saturating_pow(retries));
                    std::thread::sleep(
                        retry_after
                            .unwrap_or(backoff)
                            .min(self.config.max_retry_wait),
                    );
                    retries += 1;
                }
            }
        }
    }

    fn attempt(&self, body: &str) -> Attempt {
        let mut call = self
            .agent
            .post(&self.endpoint)
            .header("content-type", "application/json");
        if let Some(key) = &self.config.api_key {
            call = call.header("authorization", format!("Bearer {key}"));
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
            200 => interpret(&text),
            408 => Attempt::Retry(PlannerError::Timeout, retry_after),
            status if RETRYABLE_STATUSES.contains(&status) => {
                Attempt::Retry(PlannerError::Unavailable, retry_after)
            }
            _ => Attempt::Finished(Err(PlannerError::Rejected)),
        }
    }
}

fn interpret(text: &str) -> Attempt {
    let Ok(completion) = serde_json::from_str::<Completion>(text) else {
        return Attempt::Finished(Err(PlannerError::Unavailable));
    };
    let usage = completion.usage.map(|usage| {
        let cached = usage
            .prompt_tokens_details
            .map_or(0, |details| details.cached_tokens);
        TokenUsage {
            input: usage.prompt_tokens.saturating_sub(cached),
            output: usage.completion_tokens,
            cache_read: cached,
            cache_creation: 0,
        }
    });
    let Some(choice) = completion.choices.into_iter().next() else {
        return Attempt::Finished(Err(PlannerError::Unavailable));
    };
    match choice.finish_reason.as_deref() {
        Some("length") => return Attempt::Finished(Err(PlannerError::Truncated)),
        Some("content_filter") => return Attempt::Finished(Err(PlannerError::Refused)),
        _ => {}
    }
    let message = choice.message.unwrap_or(Message {
        content: None,
        refusal: None,
    });
    if message
        .refusal
        .is_some_and(|refusal| !refusal.trim().is_empty())
    {
        return Attempt::Finished(Err(PlannerError::Refused));
    }
    match message.content {
        Some(content) if !content.trim().is_empty() => Attempt::Finished(Ok(PlannerReply {
            text: content,
            usage,
        })),
        _ => Attempt::Retry(PlannerError::Unavailable, None),
    }
}

impl Planner for OpenAiCompatiblePlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let body = self.request_body(request).to_string();
        self.send_with_retries(&body)
    }
}
