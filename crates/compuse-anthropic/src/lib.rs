mod config;
mod planner;
mod schema;

pub use config::{AnthropicConfig, ConfigError, Credential, Effort, ProxySetting};
pub use planner::AnthropicPlanner;
pub use schema::plan_schema;

pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
pub const API_VERSION: &str = "2026-10-21";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
pub const SERVER_FALLBACK_MODELS: [&str; 5] = [
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
];
