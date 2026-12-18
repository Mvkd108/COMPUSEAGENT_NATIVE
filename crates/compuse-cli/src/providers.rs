use compuse_agent::{EscalatingPlanner, EscalationPolicy, Planner};
use compuse_anthropic::{AnthropicConfig, AnthropicPlanner, Effort};
use compuse_openai::{OpenAiCompatibleConfig, OpenAiCompatiblePlanner};

use crate::args::Arguments;
use crate::cli_planner::{CliBrain, CliSubprocessPlanner};

pub const PROVIDERS: [&str; 14] = [
    "anthropic",
    "openai",
    "gemini",
    "openrouter",
    "groq",
    "xai",
    "deepseek",
    "fireworks",
    "claude-cli",
    "codex-cli",
    "gemini-cli",
    "local-tiny",
    "ollama",
    "vllm",
];

fn environment(name: &str) -> Option<String> {
    crate::config::stored_key(name)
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
    pub compact_shortlist: Option<usize>,
    build: Box<dyn Fn() -> Box<dyn Planner>>,
}

impl ProviderChoice {
    pub fn planner(&self) -> Box<dyn Planner> {
        (self.build)()
    }
}

pub fn choose(arguments: &Arguments) -> Result<ProviderChoice, String> {
    let saved_config = crate::config::load_config();
    let default_provider = if let Some(saved) = saved_config.default_provider.as_deref()
        && PROVIDERS.contains(&saved)
    {
        saved
    } else if environment("ANTHROPIC_API_KEY").is_some()
        || environment("ANTHROPIC_AUTH_TOKEN").is_some()
    {
        "anthropic"
    } else if environment("FIREWORKS_API_KEY").is_some() {
        "fireworks"
    } else if environment("OPENAI_API_KEY").is_some() {
        "openai"
    } else if environment("GEMINI_API_KEY").is_some() {
        "gemini"
    } else if environment("OPENROUTER_API_KEY").is_some() {
        "openrouter"
    } else if environment("GROQ_API_KEY").is_some() {
        "groq"
    } else if environment("XAI_API_KEY").is_some() {
        "xai"
    } else if environment("DEEPSEEK_API_KEY").is_some() {
        "deepseek"
    } else {
        "anthropic"
    };
    let selected_provider = arguments.value("provider").unwrap_or(default_provider);
    let explicit_model = arguments.value("model").map(str::to_owned).or_else(|| {
        if arguments.value("provider").is_none() {
            saved_config.default_model.clone()
        } else {
            None
        }
    });
    let primary = build_one(
        selected_provider,
        explicit_model.clone(),
        arguments.value("base-url").map(str::to_owned),
        arguments.value("effort"),
    )?;
    if let Some(fallback_provider) = arguments.value("fallback-provider") {
        let fallback = build_one(
            fallback_provider,
            arguments.value("fallback-model").map(str::to_owned),
            arguments.value("fallback-base-url").map(str::to_owned),
            arguments.value("fallback-effort"),
        )?;
        let label = format!("{}->{}", primary.label, fallback.label);
        let compact_shortlist = primary.compact_shortlist;
        let build_primary = primary.build;
        let build_fallback = fallback.build;
        return Ok(ProviderChoice {
            label,
            compact_shortlist,
            build: Box::new(move || {
                Box::new(EscalatingPlanner::new(
                    build_primary(),
                    build_fallback(),
                    EscalationPolicy::default(),
                ))
            }),
        });
    }
    let vision_model = arguments
        .value("vision-model")
        .map(str::to_owned)
        .or_else(|| {
            if selected_provider == "fireworks" && explicit_model.is_none() {
                Some("accounts/fireworks/models/qwen4-max".to_owned())
            } else {
                None
            }
        });
    let Some(vision_model) = vision_model else {
        return Ok(primary);
    };
    let vision_fallback = build_one(
        selected_provider,
        Some(vision_model),
        arguments.value("base-url").map(str::to_owned),
        arguments.value("effort"),
    )?;
    let label = format!("{}->{}", primary.label, vision_fallback.label);
    let compact_shortlist = primary.compact_shortlist;
    let build_primary = primary.build;
    let build_fallback = vision_fallback.build;
    Ok(ProviderChoice {
        label,
        compact_shortlist,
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
            compact_shortlist: None,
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
                compact_shortlist: None,
                build: Box::new(move || Box::new(AnthropicPlanner::new(config.clone()))),
            })
        }
        "openai" => {
            let key = environment("OPENAI_API_KEY").ok_or_else(|| missing("OPENAI_API_KEY"))?;
            let model = model.unwrap_or_else(|| "gpt-4.1-mini".to_owned());
            let mut config = OpenAiCompatibleConfig::openai(key, model);
            if let Some(url) = base_url {
                config.base_url = url;
            }
            Ok(openai(config))
        }
        "gemini" => {
            let key = environment("GEMINI_API_KEY").ok_or_else(|| missing("GEMINI_API_KEY"))?;
            let model = model.unwrap_or_else(|| "gemini-2.5-flash".to_owned());
            let mut config = OpenAiCompatibleConfig::new(
                base_url.unwrap_or_else(|| {
                    "https://generativelanguage.googleapis.com/v1beta/openai".to_owned()
                }),
                Some(key),
                model,
            );
            config.output = compuse_openai::OutputMode::JsonObject;
            config.token_field = compuse_openai::TokenField::MaxTokens;
            Ok(openai(config))
        }
        "openrouter" => {
            let key =
                environment("OPENROUTER_API_KEY").ok_or_else(|| missing("OPENROUTER_API_KEY"))?;
            let model = model.unwrap_or_else(|| "qwen/qwen2.5-vl-72b-instruct".to_owned());
            let mut config = OpenAiCompatibleConfig::new(
                base_url.unwrap_or_else(|| "https://openrouter.ai/api/v1".to_owned()),
                Some(key),
                model,
            );
            config.output = compuse_openai::OutputMode::JsonObject;
            config.token_field = compuse_openai::TokenField::MaxTokens;
            Ok(openai(config))
        }
        "groq" => {
            let key = environment("GROQ_API_KEY").ok_or_else(|| missing("GROQ_API_KEY"))?;
            let model =
                model.unwrap_or_else(|| "meta-llama/llama-4-scout-17b-16e-instruct".to_owned());
            let mut config = OpenAiCompatibleConfig::new(
                base_url.unwrap_or_else(|| "https://api.groq.com/openai/v1".to_owned()),
                Some(key),
                model,
            );
            config.output = compuse_openai::OutputMode::JsonObject;
            config.token_field = compuse_openai::TokenField::MaxTokens;
            Ok(openai(config))
        }
        "xai" => {
            let key = environment("XAI_API_KEY").ok_or_else(|| missing("XAI_API_KEY"))?;
            let model = model.unwrap_or_else(|| "grok-2-vision-1212".to_owned());
            let mut config = OpenAiCompatibleConfig::new(
                base_url.unwrap_or_else(|| "https://api.x.ai/v1".to_owned()),
                Some(key),
                model,
            );
            config.output = compuse_openai::OutputMode::JsonObject;
            config.token_field = compuse_openai::TokenField::MaxTokens;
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
        "claude-cli" => {
            let label = match &model {
                Some(m) => format!("{}:{m}", CliBrain::Claude.label()),
                None => CliBrain::Claude.label().to_owned(),
            };
            Ok(ProviderChoice {
                label,
                compact_shortlist: None,
                build: Box::new(move || {
                    Box::new(CliSubprocessPlanner::new(CliBrain::Claude, model.clone()))
                }),
            })
        }
        "codex-cli" => {
            let label = match &model {
                Some(m) => format!("{}:{m}", CliBrain::Codex.label()),
                None => CliBrain::Codex.label().to_owned(),
            };
            Ok(ProviderChoice {
                label,
                compact_shortlist: None,
                build: Box::new(move || {
                    Box::new(CliSubprocessPlanner::new(CliBrain::Codex, model.clone()))
                }),
            })
        }
        "gemini-cli" => {
            let label = match &model {
                Some(m) => format!("{}:{m}", CliBrain::Gemini.label()),
                None => CliBrain::Gemini.label().to_owned(),
            };
            Ok(ProviderChoice {
                label,
                compact_shortlist: None,
                build: Box::new(move || {
                    Box::new(CliSubprocessPlanner::new(CliBrain::Gemini, model.clone()))
                }),
            })
        }
        "local-tiny" => {
            let model = model.unwrap_or_else(|| "qwen3:1.7b".to_owned());
            let mut config = OpenAiCompatibleConfig::ollama(model);
            config.output = compuse_openai::OutputMode::JsonSchema;
            config.reasoning_effort = Some("none".to_owned());
            config.max_tokens = 512;
            if let Some(url) = base_url {
                config.base_url = url;
            }
            let mut choice = openai(config);
            choice.compact_shortlist = Some(compuse_agent::COMPACT_SHORTLIST_ELEMENTS);
            Ok(choice)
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
