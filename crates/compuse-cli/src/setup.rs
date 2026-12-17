use std::path::PathBuf;
#[cfg(any(windows, target_os = "linux"))]
use std::time::Instant;

#[cfg(any(windows, target_os = "linux"))]
use compuse_agent::Backend;

use crate::args::Arguments;
use crate::sessions::data_directory;

fn has_env(name: &str) -> bool {
    std::env::var(name)
        .ok()
        .is_some_and(|value| !value.trim().is_empty())
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

pub fn run(_arguments: &Arguments) -> Result<(), String> {
    println!("compuse setup check\n");

    let fw = has_env("FIREWORKS_API_KEY");
    let anthropic = has_env("ANTHROPIC_API_KEY") || has_env("ANTHROPIC_AUTH_TOKEN");
    let openai = has_env("OPENAI_API_KEY");
    let deepseek = has_env("DEEPSEEK_API_KEY");

    println!("Providers:");
    println!(
        "  fireworks (deepseek-v4p1-flash): {}",
        if fw {
            "ready (FIREWORKS_API_KEY set)"
        } else {
            "missing FIREWORKS_API_KEY"
        }
    );
    println!(
        "  anthropic:                       {}",
        if anthropic { "ready" } else { "not set" }
    );
    println!(
        "  openai:                          {}",
        if openai { "ready" } else { "not set" }
    );
    println!(
        "  deepseek:                        {}",
        if deepseek { "ready" } else { "not set" }
    );

    if let Some(dir) = data_directory() {
        let world_path = dir.join("world.json");
        let world_state = match std::fs::read(&world_path) {
            Ok(bytes) => {
                #[cfg(windows)]
                {
                    if compuse_windows::dpapi::is_sealed(&bytes) {
                        "present (DPAPI encrypted)"
                    } else {
                        "present (plaintext; will encrypt on next save)"
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = bytes;
                    "present"
                }
            }
            Err(_) => "not created yet",
        };
        println!("\nStorage:");
        println!("  data dir:   {}", dir.display());
        println!("  world.json: {world_state}");
    }

    #[cfg(windows)]
    {
        println!("\nWindows native checks:");
        let dpapi_ok = compuse_windows::dpapi::seal(b"compuse-check", b"compuse.check")
            .and_then(|sealed| compuse_windows::dpapi::unseal(&sealed, b"compuse.check"))
            .is_ok_and(|plain| plain == b"compuse-check");
        println!(
            "  DPAPI encryption: {}",
            if dpapi_ok { "ok" } else { "failed" }
        );
        match compuse_windows::WindowTarget::foreground() {
            Ok(target) => {
                let app = target.image_name().to_owned();
                let start = Instant::now();
                match compuse_windows::WindowsBackend::attach(target)
                    .map_err(|error| error.to_string())
                    .and_then(|mut backend| backend.snapshot().map_err(|error| error.to_string()))
                {
                    Ok(raw) => println!(
                        "  UIA snapshot:     ok ({app}, {} elements in {:.1} ms)",
                        raw.elements.len(),
                        start.elapsed().as_secs_f64() * 1000.0
                    ),
                    Err(error) => println!("  UIA snapshot:     skipped ({error})"),
                }
            }
            Err(error) => println!("  UIA snapshot:     skipped ({error})"),
        }
    }

    #[cfg(target_os = "linux")]
    {
        println!("\nLinux native checks:");
        let display = compuse_linux::mapping::DisplayServer::detect();
        println!("  display server:   {display:?}");
        let keyring_ok = compuse_linux::keyring::is_available();
        println!(
            "  secret-service:   {}",
            if keyring_ok {
                "available"
            } else {
                "unavailable (using private config file)"
            }
        );
        match compuse_linux::LinuxWindowTarget::foreground() {
            Ok(target) => {
                let app = target.image_name().to_owned();
                let start = Instant::now();
                match compuse_linux::LinuxBackend::attach(target)
                    .map_err(|error| error.to_string())
                    .and_then(|mut backend| backend.snapshot().map_err(|error| error.to_string()))
                {
                    Ok(raw) => println!(
                        "  AT-SPI2 snapshot: ok ({app}, {} elements in {:.1} ms)",
                        raw.elements.len(),
                        start.elapsed().as_secs_f64() * 1000.0
                    ),
                    Err(error) => println!("  AT-SPI2 snapshot: skipped ({error})"),
                }
            }
            Err(error) => println!("  AT-SPI2 snapshot: skipped ({error})"),
        }
    }

    if let Some(home) = home_dir() {
        let claude_settings = home.join(".claude").join("settings.json");
        let claude_wired = std::fs::read_to_string(&claude_settings)
            .ok()
            .is_some_and(|text| text.contains("compuse hook claude"));
        let codex_config = home.join(".codex").join("config.toml");
        let codex_wired = std::fs::read_to_string(&codex_config)
            .ok()
            .is_some_and(|text| text.contains("compuse"));
        println!("\nAgent hooks:");
        println!(
            "  Claude Code: {}",
            if claude_wired {
                "installed"
            } else {
                "not installed (run `compuse hook --config claude`)"
            }
        );
        println!(
            "  Codex:       {}",
            if codex_wired {
                "installed"
            } else {
                "not installed (run `compuse hook --config codex`)"
            }
        );
    }

    println!("\nQuick start:");
    if !fw && !anthropic && !openai && !deepseek {
        println!("  1. Set a key:  $env:FIREWORKS_API_KEY = \"fw_...\"");
    }
    println!("  - Run a task:  compuse run --app notepad.exe --memory mem.json \"type hello\"");
    println!("  - Watch + tray: compuse companion watch --persist --notify --tray");
    println!("  - Run eval:    compuse eval --provider fireworks --passes 2 --memory mem.json");
    println!("  - MCP server:  compuse mcp serve");
    Ok(())
}
