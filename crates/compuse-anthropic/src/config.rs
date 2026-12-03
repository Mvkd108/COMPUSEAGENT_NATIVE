use std::fmt;
use std::time::Duration;

use crate::{DEFAULT_BASE_URL, DEFAULT_MODEL};

#[derive(Clone, PartialEq, Eq)]
pub enum Credential {
    ApiKey(String),
    BearerToken(String),
}

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ApiKey(_) => "ApiKey([redacted])",
            Self::BearerToken(_) => "BearerToken([redacted])",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxySetting {
    FromEnvironment,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnthropicConfig {
    pub base_url: String,
    pub credential: Credential,
    pub model: String,
    pub effort: Effort,
    pub max_tokens: u32,
    pub request_timeout: Duration,
    pub max_retries: u32,
    pub max_retry_wait: Duration,
    pub server_fallbacks: bool,
    pub proxy: ProxySetting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    MissingCredential,
}

impl AnthropicConfig {
    pub fn new(credential: Credential) -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            credential,
            model: DEFAULT_MODEL.to_owned(),
            effort: Effort::Medium,
            max_tokens: 16_000,
            request_timeout: Duration::from_secs(120),
            max_retries: 2,
            max_retry_wait: Duration::from_secs(20),
            server_fallbacks: true,
            proxy: ProxySetting::FromEnvironment,
        }
    }

    pub fn from_env() -> Result<Self, ConfigError> {
        let read = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let credential = read("ANTHROPIC_API_KEY")
            .map(Credential::ApiKey)
            .or_else(|| read("ANTHROPIC_AUTH_TOKEN").map(Credential::BearerToken))
            .ok_or(ConfigError::MissingCredential)?;
        let mut config = Self::new(credential);
        if let Some(base_url) = read("ANTHROPIC_BASE_URL") {
            config.base_url = base_url;
        }
        Ok(config)
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("set ANTHROPIC_API_KEY, or ANTHROPIC_AUTH_TOKEN for an OAuth token")
    }
}

impl std::error::Error for ConfigError {}
