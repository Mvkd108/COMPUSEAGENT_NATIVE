use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::args::Arguments;
use crate::sessions::data_directory;

#[cfg(any(windows, target_os = "macos"))]
const CONFIG_ENTROPY: &[u8] = b"compuse.config.v1";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UserConfig {
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[cfg(windows)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orb_position: Option<(i32, i32)>,
}

fn config_path() -> Result<PathBuf, String> {
    data_directory()
        .map(|dir| dir.join("config.json"))
        .ok_or_else(|| "cannot find a data directory; set COMPUSE_HOME".to_owned())
}

pub fn load_config() -> UserConfig {
    read_config().unwrap_or_default()
}

fn read_config() -> Result<UserConfig, String> {
    let Ok(path) = config_path() else {
        return Ok(UserConfig::default());
    };
    let raw = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(UserConfig::default()),
        Err(error) => return Err(format!("could not read config: {error}")),
    };
    #[cfg(any(windows, target_os = "macos"))]
    let plain = crate::storage::unseal(&raw, CONFIG_ENTROPY)
        .map_err(|error| format!("could not decrypt config: {error}"))?;
    #[cfg(not(any(windows, target_os = "macos")))]
    let plain = raw;
    serde_json::from_slice(&plain).map_err(|_| "invalid configuration".to_owned())
}

pub fn save_config(config: &UserConfig) -> Result<(), String> {
    let path = config_path()?;
    if let Some(parent) = path.parent() {
        compuse_switchboard::create_private_directory(parent)
            .map_err(|error| format!("could not create config directory: {error}"))?;
    }
    let plain = serde_json::to_vec_pretty(config).map_err(|error| error.to_string())?;
    #[cfg(any(windows, target_os = "macos"))]
    let bytes = crate::storage::seal(&plain, CONFIG_ENTROPY)
        .map_err(|error| format!("could not encrypt config: {error}"))?;
    #[cfg(not(any(windows, target_os = "macos")))]
    let bytes = plain;
    let staging = path.with_extension("json.tmp");
    std::fs::write(&staging, &bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&staging, &path).map_err(|error| error.to_string())
}

pub fn stored_key(env_name: &str) -> Option<String> {
    if let Ok(value) = std::env::var(env_name)
        && !value.trim().is_empty()
    {
        return Some(value);
    }
    #[cfg(target_os = "linux")]
    if let Ok(Some(secret)) =
        compuse_linux::keyring::lookup_secret(compuse_linux::keyring::DEFAULT_SERVICE, env_name)
        && !secret.trim().is_empty()
    {
        return Some(secret);
    }
    load_config()
        .keys
        .get(env_name)
        .cloned()
        .filter(|value| !value.trim().is_empty())
}

#[cfg(windows)]
pub fn has_any_api_key() -> bool {
    [
        "FIREWORKS_API_KEY",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "OPENAI_API_KEY",
        "GEMINI_API_KEY",
        "OPENROUTER_API_KEY",
        "GROQ_API_KEY",
        "XAI_API_KEY",
        "DEEPSEEK_API_KEY",
    ]
    .iter()
    .any(|name| stored_key(name).is_some())
}

#[cfg(windows)]
pub fn detect_provider_for_key(raw_key: &str) -> (&'static str, &'static str) {
    let trimmed = raw_key.trim();
    if trimmed.starts_with("fw_") {
        ("fireworks", "FIREWORKS_API_KEY")
    } else if trimmed.starts_with("sk-ant-") {
        ("anthropic", "ANTHROPIC_API_KEY")
    } else if trimmed.starts_with("sk-or-") {
        ("openrouter", "OPENROUTER_API_KEY")
    } else if trimmed.starts_with("AIza") {
        ("gemini", "GEMINI_API_KEY")
    } else if trimmed.starts_with("gsk_") {
        ("groq", "GROQ_API_KEY")
    } else if trimmed.starts_with("xai-") {
        ("xai", "XAI_API_KEY")
    } else if trimmed.starts_with("sk-") {
        ("openai", "OPENAI_API_KEY")
    } else {
        ("fireworks", "FIREWORKS_API_KEY")
    }
}

#[cfg(windows)]
pub fn save_detected_key(raw_key: &str) -> Result<&'static str, String> {
    let trimmed = raw_key.trim();
    if trimmed.is_empty() {
        return Err("API key cannot be empty".to_owned());
    }
    let (provider, env_name) = detect_provider_for_key(trimmed);
    let mut cfg = read_config()?;
    cfg.keys.insert(env_name.to_owned(), trimmed.to_owned());
    cfg.default_provider = Some(provider.to_owned());
    save_config(&cfg)?;
    Ok(provider)
}

#[cfg(windows)]
pub fn save_default_provider(provider: &str, model: Option<&str>) -> Result<(), String> {
    let mut cfg = read_config()?;
    cfg.default_provider = Some(provider.to_owned());
    cfg.default_model = model.map(str::to_owned);
    save_config(&cfg)
}

fn env_for_provider(provider: &str) -> Result<&'static str, String> {
    match provider.to_lowercase().as_str() {
        "fireworks" => Ok("FIREWORKS_API_KEY"),
        "anthropic" => Ok("ANTHROPIC_API_KEY"),
        "openai" => Ok("OPENAI_API_KEY"),
        "gemini" => Ok("GEMINI_API_KEY"),
        "openrouter" => Ok("OPENROUTER_API_KEY"),
        "groq" => Ok("GROQ_API_KEY"),
        "xai" => Ok("XAI_API_KEY"),
        "deepseek" => Ok("DEEPSEEK_API_KEY"),
        "vllm" => Ok("VLLM_API_KEY"),
        other => Err(format!(
            "unknown provider {other}; use fireworks, anthropic, openai, gemini, openrouter, groq, xai, deepseek, or vllm"
        )),
    }
}

pub fn run(arguments: &Arguments) -> Result<(), String> {
    match arguments.positional.first().map(String::as_str) {
        Some("show") | None => show(),
        Some("set-key") => set_key(arguments),
        Some("startup") => startup(arguments),
        Some(other) => Err(format!(
            "unknown config subcommand {other}; use show, set-key, or startup"
        )),
    }
}

fn show() -> Result<(), String> {
    let config = read_config()?;
    println!("Compuse configuration (DPAPI on Windows, Keychain on macOS):");
    for provider in ["fireworks", "anthropic", "openai", "deepseek"] {
        let env_name = env_for_provider(provider)?;
        let state = if std::env::var(env_name)
            .ok()
            .is_some_and(|v| !v.trim().is_empty())
        {
            "set in environment"
        } else if config.keys.contains_key(env_name) {
            "saved in encrypted config"
        } else {
            "not set"
        };
        println!("  {provider:<12} {state}");
    }
    if let Some(p) = &config.default_provider {
        println!("  default provider: {p}");
    }
    if let Some(m) = &config.default_model {
        println!("  default model:    {m}");
    }
    Ok(())
}

fn set_key(arguments: &Arguments) -> Result<(), String> {
    let provider = arguments
        .positional
        .get(1)
        .map(String::as_str)
        .ok_or("usage: compuse config set-key fireworks|anthropic|openai|deepseek")?;
    let env_name = env_for_provider(provider)?;
    let key = if let Some(val) = arguments.value("value") {
        val.trim().to_owned()
    } else {
        eprint!("Paste {env_name}: ");
        let _ = io::stderr().flush();
        let mut line = String::new();
        io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|error| format!("could not read key: {error}"))?;
        line.trim().to_owned()
    };
    if key.is_empty() {
        return Err("key cannot be empty".to_owned());
    }
    #[cfg(target_os = "linux")]
    if compuse_linux::keyring::is_available()
        && compuse_linux::keyring::store_secret(
            compuse_linux::keyring::DEFAULT_SERVICE,
            env_name,
            &key,
        )
        .is_ok()
    {
        println!("Saved {env_name} in Linux Secret Service keyring.");
        return Ok(());
    }
    let mut config = read_config()?;
    config.keys.insert(env_name.to_owned(), key);
    save_config(&config)?;
    println!("Saved {env_name} securely.");
    Ok(())
}

#[cfg(windows)]
fn startup(arguments: &Arguments) -> Result<(), String> {
    let mode = arguments
        .positional
        .get(1)
        .map(String::as_str)
        .ok_or("usage: compuse config startup on|off")?;
    let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    match mode {
        "on" => {
            let exe = std::env::current_exe().map_err(|error| error.to_string())?;
            let value = format!("\"{}\" tray", exe.display());
            let status = std::process::Command::new("reg")
                .args([
                    "add",
                    run_key,
                    "/v",
                    "CompuseTray",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &value,
                    "/f",
                ])
                .status()
                .map_err(|error| format!("failed to run reg.exe: {error}"))?;
            if status.success() {
                println!("Enabled Start with Windows: {value}");
                Ok(())
            } else {
                Err("could not register startup entry".to_owned())
            }
        }
        "off" => {
            let _ = std::process::Command::new("reg")
                .args(["delete", run_key, "/v", "CompuseTray", "/f"])
                .status();
            println!("Disabled Start with Windows.");
            Ok(())
        }
        other => Err(format!("expected on or off, got {other}")),
    }
}

#[cfg(not(windows))]
fn startup(_arguments: &Arguments) -> Result<(), String> {
    Err("compuse config startup is currently supported on Windows".to_owned())
}
