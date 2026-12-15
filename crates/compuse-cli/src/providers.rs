use compuse_agent::{EscalatingPlanner, EscalationPolicy, Planner};
use compuse_anthropic::{AnthropicConfig, AnthropicPlanner, Effort};
use compuse_openai::{OpenAiCompatibleConfig, OpenAiCompatiblePlanner};

use crate::args::Arguments;

pub const PROVIDERS: [&str; 6] = [
    "anthropic",
    "openai",
    "deepseek",
    "fireworks",
    "ollama",
    "vllm",
];

fn environment(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn effort(value: &str) -> Result<Effort, String> {
    Ok(match value {
        "low" => Effort::Low,
        "medium" => Effort::Medium,
        "high" => Effort::High,
        "xhigh" => Effort::XHigh,
        "max" => Effort::Max,
        _ => return Err("--effort must be low, medium, high, xhigh, or max".to_owned()),
    })
}

pub struct ProviderChoice {
    pub label: String,
    build: Box<dyn Fn() -> Box<dyn Planner>>,
}

impl ProviderChoice {
    pub fn planner(&self) -> Box<dyn Planner> {
        (self.build)()
    }
}

pub fn choose(arguments: &Arguments) -> Result<ProviderChoice, String> {
    let default_provider = if environment("ANTHROPIC_API_KEY").is_none()
        && environment("ANTHROPIC_AUTH_TOKEN").is_none()
        && environment("FIREWORKS_API_KEY").is_some()
    {
        "fireworks"
    } else {
        "anthropic"
    };
    let primary = build_one(
        arguments.value("provider").unwrap_or(default_provider),
        arguments.value("model").map(str::to_owned),
        arguments.value("base-url").map(str::to_owned),
        arguments.value("effort"),
    )?;
    let Some(fallback_provider) = arguments.value("fallback-provider") else {
        return Ok(primary);
    };
    let fallback = build_one(
        fallback_provider,
        arguments.value("fallback-model").map(str::to_owned),
        arguments.value("fallback-base-url").map(str::to_owned),
        arguments.value("fallback-effort"),
    )?;
    let label = format!("{}->{}", primary.label, fallback.label);
    let build_primary = primary.build;
    let build_fallback = fallback.build;
    Ok(ProviderChoice {
        label,
        build: Box::new(move || {
            Box::new(EscalatingPlanner::new(
                build_primary(),
                build_fallback(),
                EscalationPolicy::default(),
            ))
        }),
    })
}

fn build_one(
    provider: &str,
    model: Option<String>,
    base_url: Option<String>,
    effort_value: Option<&str>,
) -> Result<ProviderChoice, String> {
    let missing = |variable: &str| format!("set {variable} to use --provider {provider}");
    let openai = |config: OpenAiCompatibleConfig| -> ProviderChoice {
        let label = format!("{provider}:{}", config.model);
        ProviderChoice {
            label,
            build: Box::new(move || Box::new(OpenAiCompatiblePlanner::new(config.clone()))),
        }
    };
    match provider {
        "anthropic" => {
            let mut config = AnthropicConfig::from_env().map_err(|error| error.to_string())?;
            if let Some(model) = model {
                config.model = model;
            }
            if let Some(url) = base_url {
                config.base_url = url;
            }
            if let Some(value) = effort_value {
                config.effort = effort(value)?;
            }
            let label = format!("anthropic:{}:{}", config.model, config.effort.as_str());
            Ok(ProviderChoice {
                label,
                build: Box::new(move || Box::new(AnthropicPlanner::new(config.clone()))),
            })
        }
        "openai" => {
            let key = environment("OPENAI_API_KEY").ok_or_else(|| missing("OPENAI_API_KEY"))?;
            let model = model.ok_or("--model is required for --provider openai")?;
            let mut config = OpenAiCompatibleConfig::openai(key, model);
            if let Some(url) = base_url {
                config.base_url = url;
            }
            Ok(openai(config))
        }
        "deepseek" => {
            let key = environment("DEEPSEEK_API_KEY").ok_or_else(|| missing("DEEPSEEK_API_KEY"))?;
            Ok(openai(OpenAiCompatibleConfig::deepseek(
                key,
                model.unwrap_or_else(|| "deepseek-flash".to_owned()),
            )))
        }
        "fireworks" => {
            let key =
                environment("FIREWORKS_API_KEY").ok_or_else(|| missing("FIREWORKS_API_KEY"))?;
            let mut config = OpenAiCompatibleConfig::fireworks(
                key,
                model.unwrap_or_else(|| "accounts/fireworks/models/deepseek-v4p1-flash".to_owned()),
            );
            if let Some(url) = base_url {
                config.base_url = url;
            }
            Ok(openai(config))
        }
        "ollama" => {
            let model =
                model.ok_or("--model is required for --provider ollama (for example qwen3)")?;
            let mut config = OpenAiCompatibleConfig::ollama(model);
            if let Some(url) = base_url {
                config.base_url = url;
            }
            Ok(openai(config))
        }
        "vllm" => {
            let url = base_url.ok_or(
                "--base-url is required for --provider vllm (for example http://localhost:8000/v1)",
            )?;
            let model = model.ok_or("--model is required for --provider vllm")?;
            let mut config = OpenAiCompatibleConfig::vllm(url, model);
            config.api_key = environment("VLLM_API_KEY");
            Ok(openai(config))
        }
        other => Err(format!(
            "unknown provider {other}; choose one of {}",
            PROVIDERS.join(", ")
        )),
    }
}
