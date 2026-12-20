#[cfg(any(windows, test))]
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
#[cfg(windows)]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use compuse_companion::{
    AttentionPolicy, Clock, Companion, Intervention, InterventionKind, WorldStore,
};
use compuse_observer::{Consent, Observation, PumpStats};

use crate::args::Arguments;
use crate::companion::{ask, printable};
use crate::sessions::{data_directory, now_ms};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FollowStats {
    pub observations: u64,
    pub items: u64,
    pub interventions: u64,
}

pub fn render(intervention: &Intervention) -> String {
    let kind = match intervention.kind {
        InterventionKind::Interrupt => "now",
        InterventionKind::WhileYouAreHere => "here",
        InterventionKind::Queue => "later",
    };
    let offers: Vec<String> = intervention
        .offers
        .iter()
        .map(|offer| format!("{offer:?}").to_lowercase())
        .collect();
    format!(
        "[{kind}] {} ({})",
        printable(&intervention.message),
        offers.join(", ")
    )
}

#[cfg(test)]
pub fn follow(
    observations: &Receiver<Observation>,
    companion: &mut Companion,
    keep_going: &dyn Fn() -> bool,
    now_ms: &dyn Fn() -> u64,
    show: &mut dyn FnMut(&Intervention),
) -> FollowStats {
    follow_with_hooks(
        observations,
        companion,
        keep_going,
        &|| false,
        now_ms,
        &mut |_| {},
        show,
    )
}

pub fn follow_with_hooks(
    observations: &Receiver<Observation>,
    companion: &mut Companion,
    keep_going: &dyn Fn() -> bool,
    is_paused: &dyn Fn() -> bool,
    now_ms: &dyn Fn() -> u64,
    on_tick: &mut dyn FnMut(&Companion),
    show: &mut dyn FnMut(&Intervention),
) -> FollowStats {
    let mut stats = FollowStats::default();
    while keep_going() {
        on_tick(companion);
        if !keep_going() {
            break;
        }
        match observations.recv_timeout(Duration::from_millis(250)) {
            Ok(observation) => {
                if !is_paused() {
                    stats.observations += 1;
                    stats.items += companion.observe(&observation).len() as u64;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if !is_paused() {
            for intervention in companion.review(now_ms(), None) {
                stats.interventions += 1;
                show(&intervention);
            }
        }
    }
    stats
}

type Stopper = Box<dyn FnOnce() -> PumpStats>;

fn consent_for(app: &str) -> Result<Consent, String> {
    let question = format!(
        "Watch the text of {} until you stop? It stays in memory on this machine; password fields are never read.",
        printable(app)
    );
    if !ask(&question) {
        return Err("not watching".to_owned());
    }
    let mut consent = Consent::default();
    consent.allow(app);
    Ok(consent)
}

#[cfg(windows)]
fn start(delay: u64, app: Option<&str>, out: Sender<Observation>) -> Result<Stopper, String> {
    let target = if let Some(query) = app {
        let win = compuse_windows::desktop::find_window(query)
            .ok_or_else(|| format!("no open window matches --app {query}"))?;
        eprintln!(
            "Matched {} (pid {}): {}",
            win.image_name,
            win.process_id,
            printable(&win.title)
        );
        compuse_windows::WindowTarget::from_raw_handle(win.hwnd)
            .map_err(|error| error.to_string())?
    } else {
        eprintln!("Focus the window to watch; picking it in {delay} s.");
        std::thread::sleep(Duration::from_secs(delay));
        compuse_windows::WindowTarget::foreground().map_err(|error| error.to_string())?
    };
    let consent = consent_for(target.image_name())?;
    let watcher = compuse_windows::WindowWatcher::start(
        target.raw_handle(),
        consent,
        compuse_windows::WatchTiming::default(),
        out,
    )
    .map_err(|error| error.to_string())?;
    Ok(Box::new(move || watcher.stop()))
}

#[cfg(target_os = "macos")]
fn start(delay: u64, _app: Option<&str>, out: Sender<Observation>) -> Result<Stopper, String> {
    eprintln!("Bring the app to watch to the front; picking it in {delay} s.");
    std::thread::sleep(Duration::from_secs(delay));
    let (pid, app) = {
        let backend =
            compuse_macos::MacBackend::attach_frontmost().map_err(|error| error.to_string())?;
        (backend.pid(), backend.image_name().to_owned())
    };
    let consent = consent_for(&app)?;
    let watcher =
        compuse_macos::AppWatcher::start(pid, consent, compuse_macos::WatchTiming::default(), out)
            .map_err(|error| error.to_string())?;
    Ok(Box::new(move || watcher.stop()))
}

#[cfg(target_os = "linux")]
fn start(delay: u64, app: Option<&str>, out: Sender<Observation>) -> Result<Stopper, String> {
    let target = if let Some(query) = app {
        let target = compuse_linux::LinuxWindowTarget::from_query(query)
            .map_err(|error| error.to_string())?;
        eprintln!(
            "Matched {} (pid {}): {}",
            target.image_name(),
            target.process_id(),
            printable(target.title())
        );
        target
    } else {
        eprintln!("Focus the window to watch; picking it in {delay} s.");
        std::thread::sleep(Duration::from_secs(delay));
        compuse_linux::LinuxWindowTarget::foreground().map_err(|error| error.to_string())?
    };
    let consent = consent_for(target.image_name())?;
    let watcher = compuse_linux::WindowWatcher::start(
        target,
        consent,
        compuse_linux::WatchTiming::default(),
        out,
    )
    .map_err(|error| error.to_string())?;
    Ok(Box::new(move || watcher.stop()))
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn start(delay: u64, _app: Option<&str>, out: Sender<Observation>) -> Result<Stopper, String> {
    let _ = (
        delay,
        out,
        consent_for as fn(&str) -> Result<Consent, String>,
    );
    Err("watching needs Windows, macOS, or Linux".to_owned())
}

fn utc_offset(arguments: &Arguments) -> Result<i32, String> {
    arguments.value("utc-offset").map_or(Ok(0), |value| {
        value
            .parse::<i32>()
            .ok()
            .filter(|minutes| minutes.abs() <= 14 * 60)
            .ok_or_else(|| {
                "--utc-offset must be minutes east of UTC, for example 330 or -300".to_owned()
            })
    })
}

pub fn watch(arguments: &Arguments) -> Result<(), String> {
    let minutes = arguments.number("minutes")?.unwrap_or(60);
    let delay = arguments.number("delay")?.unwrap_or(3);
    let clock = Clock {
        utc_offset_minutes: utc_offset(arguments)?,
        ..Clock::default()
    };
    let (out, observations) = mpsc::channel();
    let stopper = start(delay, arguments.value("app"), out)?;
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopped);
    ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))
        .map_err(|error| format!("could not install the Ctrl+C handler: {error}"))?;
    eprintln!("Watching for {minutes} min; press Ctrl+C to stop.");
    let until = Instant::now() + Duration::from_secs(minutes * 60);
    let keep_going = || !stopped.load(Ordering::SeqCst) && Instant::now() < until;
    let store = if let Some(path) = arguments.value("world") {
        Some(WorldStore::new(PathBuf::from(path)))
    } else if arguments.value("persist").is_some() {
        let base = data_directory()
            .ok_or_else(|| "cannot find a data directory; pass --world FILE".to_owned())?;
        Some(WorldStore::new(base.join("world.json")))
    } else {
        None
    };
    let initial_world = match &store {
        Some(store) => crate::storage::load_world(store)
            .map_err(|error| format!("could not load {}: {error}", store.path().display()))?,
        None => compuse_companion::World::default(),
    };
    let notify = arguments.value("notify").is_some();
    let use_tray = arguments.value("tray").is_some();
    let paused = Arc::new(AtomicBool::new(false));
    #[cfg(windows)]
    let tray = if use_tray {
        let (handle, rx) =
            compuse_windows::tray::TrayHandle::start("Compuse — Watching (Ctrl+Alt+P)")
                .map_err(|error| format!("could not start Windows tray icon: {error}"))?;
        eprintln!("Tray active: Ctrl+Alt+P to pause/resume, Ctrl+Alt+S for switchboard status.");
        Some((handle, rx))
    } else {
        None
    };
    #[cfg(not(windows))]
    if use_tray {
        return Err("--tray is currently supported on Windows".to_owned());
    }
    let mut companion = Companion::with_world(clock, AttentionPolicy::default(), initial_world);
    let is_paused = || paused.load(Ordering::SeqCst);
    let stats = follow_with_hooks(
        &observations,
        &mut companion,
        &keep_going,
        &is_paused,
        &now_ms,
        &mut |companion| {
            #[cfg(windows)]
            if let Some((handle, rx)) = &tray {
                while let Ok(event) = rx.try_recv() {
                    match event {
                        compuse_windows::tray::TrayEvent::TogglePause => {
                            let now_paused = !paused.load(Ordering::SeqCst);
                            paused.store(now_paused, Ordering::SeqCst);
                            let tip = if now_paused {
                                "Compuse — Paused (Ctrl+Alt+P)"
                            } else {
                                "Compuse — Watching (Ctrl+Alt+P)"
                            };
                            handle.set_tooltip(tip);
                            eprintln!("{tip}");
                            let _ = crate::notify::send_notification("Compuse", tip);
                        }
                        compuse_windows::tray::TrayEvent::ShowStatus => {
                            let open = companion.world().open_items(now_ms()).count();
                            let state = if paused.load(Ordering::SeqCst) {
                                "Paused"
                            } else {
                                "Watching"
                            };
                            let summary = format!("{state} — {open} open item(s) tracked");
                            eprintln!("[status] {summary}");
                            let _ =
                                crate::notify::send_notification("Compuse Switchboard", &summary);
                        }
                        compuse_windows::tray::TrayEvent::PromptCommand => {
                            let active_app = compuse_windows::desktop::list_windows()
                                .into_iter()
                                .find(|win| win.is_foreground)
                                .map(|win| win.image_name);
                            if let Ok(Some(raw)) = compuse_windows::hud::prompt_command(
                                "Compuse — app.exe: task (Enter to run, Esc to cancel)",
                            ) && let Some((explicit_app, task)) =
                                compuse_windows::hud::parse_command(&raw)
                            {
                                let target_app = explicit_app.or(active_app);
                                if let Some(app) = target_app {
                                    eprintln!("[hud] running on {app}: {}", printable(&task));
                                    let _ = crate::notify::send_notification(
                                        "Compuse",
                                        &format!("Running on {app}: {task}"),
                                    );
                                    std::thread::spawn(move || {
                                        let Ok(exe) = std::env::current_exe() else {
                                            return;
                                        };
                                        let mut cmd = std::process::Command::new(exe);
                                        cmd.args(["run", "--app", &app]);
                                        if let Some(dir) = data_directory() {
                                            cmd.arg("--memory").arg(dir.join("memory.json"));
                                        }
                                        cmd.arg(&task);
                                        let outcome = match cmd.output() {
                                            Ok(out) if out.status.success() => {
                                                format!("Done on {app}: {task}")
                                            }
                                            Ok(_) => format!("Stopped on {app}: {task}"),
                                            Err(error) => format!("Failed to start: {error}"),
                                        };
                                        let _ =
                                            crate::notify::send_notification("Compuse", &outcome);
                                    });
                                } else {
                                    let _ = crate::notify::send_notification(
                                        "Compuse",
                                        "Prefix with app.exe: task (no foreground window detected)",
                                    );
                                }
                            }
                        }
                        compuse_windows::tray::TrayEvent::VoiceCommand => {
                            spawn_voice_command();
                        }
                        compuse_windows::tray::TrayEvent::ConfigureKey => {
                            prompt_and_save_api_key();
                        }
                        compuse_windows::tray::TrayEvent::Quit => {
                            stopped.store(true, Ordering::SeqCst);
                        }
                    }
                }
            }
            #[cfg(not(windows))]
            let _ = companion;
        },
        &mut |intervention| {
            println!("{}", render(intervention));
            if notify && intervention.kind == InterventionKind::Interrupt {
                let _ = crate::notify::send_notification("Compuse", &intervention.message);
            }
        },
    );
    #[cfg(windows)]
    if let Some((handle, _)) = tray {
        handle.stop();
    }
    if let Some(store) = &store {
        crate::storage::save_world(store, companion.world())
            .map_err(|error| format!("could not save {}: {error}", store.path().display()))?;
    }
    let capture = stopper();
    eprintln!(
        "Stopped. {} new line(s), {} item(s), {} nudge(s); {} read(s), {} refused, {} password field(s) skipped.",
        stats.observations,
        stats.items,
        stats.interventions,
        capture.reads,
        capture.reads_refused,
        capture.capture.password_lines_dropped
    );
    Ok(())
}

#[cfg(windows)]
fn prompt_and_save_api_key() {
    if let Ok(Some(raw)) = compuse_windows::hud::prompt_secret(
        "Compuse Setup — Paste Fireworks (fw_...), OpenAI (sk-...), or Anthropic key & press Enter",
    ) {
        match crate::config::save_detected_key(&raw) {
            Ok(provider) => {
                let _ = crate::notify::send_notification(
                    "Compuse Setup",
                    &format!("Saved {provider} API key (DPAPI encrypted)."),
                );
            }
            Err(error) => {
                let _ = crate::notify::send_notification("Compuse Setup", &error);
            }
        }
    }
}

#[cfg(windows)]
fn format_open_commitments_summary() -> String {
    let Some(dir) = data_directory() else {
        return "Ready (Ctrl+Alt+Space)".to_owned();
    };
    let store = WorldStore::new(dir.join("world.json"));
    let Ok(world) = crate::storage::load_world(&store) else {
        return "Ready (Ctrl+Alt+Space) — 0 open item(s)".to_owned();
    };
    let items: Vec<_> = world.open_items(now_ms()).collect();
    if items.is_empty() {
        return "Ready (Ctrl+Alt+Space) — 0 open item(s)".to_owned();
    }
    let mut lines = vec![format!("{} open item(s) — type do:1 in HUD:", items.len())];
    for (idx, item) in items.iter().take(3).enumerate() {
        let title: String = item.summary.chars().take(60).collect();
        lines.push(format!("#{} {title}", idx + 1));
    }
    lines.join("\n")
}

#[cfg(windows)]
fn delegate_open_commitment(index_one_based: usize) {
    let Some(dir) = data_directory() else {
        let _ = crate::notify::send_notification("Compuse", "No data directory available.");
        return;
    };
    let store = WorldStore::new(dir.join("world.json"));
    let Ok(world) = crate::storage::load_world(&store) else {
        let _ = crate::notify::send_notification("Compuse", "No saved commitments yet.");
        return;
    };
    let items: Vec<_> = world.open_items(now_ms()).collect();
    let Some(item) = index_one_based
        .checked_sub(1)
        .and_then(|idx| items.get(idx))
    else {
        let _ = crate::notify::send_notification(
            "Compuse",
            &format!("No commitment #{index_one_based} ({} open).", items.len()),
        );
        return;
    };
    let item_id = item.id.to_string();
    let summary = item.summary.clone();
    let _ = crate::notify::send_notification("Compuse Delegate", &format!("Delegating: {summary}"));
    std::thread::spawn(move || {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let message = match std::process::Command::new(exe)
            .args(["delegate", "--prepare", &item_id])
            .output()
        {
            Ok(out) if out.status.success() => format!("Delegated: {summary}"),
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                format!(
                    "Delegate stopped: {}",
                    err.chars().take(180).collect::<String>()
                )
            }
            Err(error) => format!("Failed to start delegate: {error}"),
        };
        let _ = crate::notify::send_notification("Compuse Delegate", &message);
    });
}

#[cfg(windows)]
fn spawn_job_watch(
    needle: String,
    target: Option<String>,
    panel: Option<Arc<compuse_windows::panel::CompanionPanel>>,
) {
    let intro = format!(
        "Watching {} for \"{needle}\" (up to 10 min)...",
        target.as_deref().unwrap_or("active window")
    );
    if let Some(p) = &panel {
        p.set_status(&format!("Watching for \"{needle}\"..."));
        p.append_line("Watch", &intro);
    } else {
        let _ = crate::notify::send_notification("Compuse Watch", &intro);
    }
    std::thread::spawn(move || {
        let needle_lower = needle.to_lowercase();
        let deadline = std::time::Instant::now() + Duration::from_secs(600);
        let mut found = false;
        while std::time::Instant::now() < deadline {
            let matched = compuse_windows::desktop::list_windows()
                .into_iter()
                .filter(|w| {
                    target
                        .as_deref()
                        .is_none_or(|t| w.image_name.eq_ignore_ascii_case(t))
                })
                .any(|w| w.title.to_lowercase().contains(&needle_lower));
            if matched {
                found = true;
                break;
            }
            if let Some(app_name) = &target
                && let Ok(exe) = std::env::current_exe()
                && let Ok(out) = std::process::Command::new(exe)
                    .args(["snapshot", "--app", app_name])
                    .output()
                && String::from_utf8_lossy(&out.stdout)
                    .to_lowercase()
                    .contains(&needle_lower)
            {
                found = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
        if found {
            let msg = format!("Detected \"{needle}\"!");
            if let Some(p) = &panel {
                p.append_line("Watch", &msg);
            }
            let _ = crate::notify::send_notification("Compuse Watch", &msg);
            compuse_windows::tts::speak_async(&msg);
        } else if let Some(p) = &panel {
            p.append_line("Watch", &format!("Timed out waiting for \"{needle}\"."));
        }
        if let Some(p) = &panel {
            p.set_status("Ready");
        }
    });
}

#[cfg(windows)]
pub fn dispatch_hud_input(raw: &str, active_app: Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.eq_ignore_ascii_case("setup") || trimmed.eq_ignore_ascii_case("key") {
        prompt_and_save_api_key();
        return;
    }
    if trimmed.eq_ignore_ascii_case("commitments") || trimmed.eq_ignore_ascii_case("queue") {
        let summary = format_open_commitments_summary();
        let _ = crate::notify::send_notification("Compuse Commitments", &summary);
        return;
    }
    if let Some(rest) = trimmed
        .strip_prefix("watch:")
        .or_else(|| trimmed.strip_prefix("wait:"))
    {
        let needle = rest.trim().to_owned();
        if !needle.is_empty() {
            spawn_job_watch(needle, active_app, None);
            return;
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("do:")
        .or_else(|| trimmed.strip_prefix("delegate:"))
        && let Ok(index) = rest.trim().parse::<usize>()
    {
        delegate_open_commitment(index);
        return;
    }
    let _ = dispatch_voice_input(trimmed, active_app);
}

#[cfg(windows)]
pub fn dispatch_voice_input(
    trimmed: &str,
    active_app: Option<String>,
) -> Option<std::thread::JoinHandle<()>> {
    let (explicit_app, body) = compuse_windows::hud::parse_command(trimmed)?;
    let target_is_fg = match (&explicit_app, &active_app) {
        (Some(exp), Some(act)) => Some(exp.eq_ignore_ascii_case(act)),
        (Some(_), None) => Some(false),
        (None, Some(_)) => Some(true),
        (None, None) => None,
    };
    let mode = crate::mode::select_mode(None, trimmed, target_is_fg)
        .unwrap_or(crate::mode::ExecutionMode::Foreground);

    match mode {
        crate::mode::ExecutionMode::Point => {
            let query = trimmed
                .strip_prefix("point:")
                .map(str::trim)
                .unwrap_or(trimmed)
                .to_owned();
            let target_app = explicit_app.or(active_app);
            Some(std::thread::spawn(move || {
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("point");
                if let Some(app) = &target_app {
                    cmd.args(["--app", app]);
                }
                cmd.args(["--", &query]);
                let _ = cmd.output();
            }))
        }
        crate::mode::ExecutionMode::Vision => {
            let question = trimmed
                .strip_prefix('?')
                .or_else(|| trimmed.strip_prefix("see:"))
                .or_else(|| trimmed.strip_prefix("find:"))
                .map(str::trim)
                .unwrap_or(trimmed)
                .to_owned();
            let target_app = explicit_app.or(active_app);
            let _ =
                crate::notify::send_notification("Compuse Vision", &format!("Looking: {question}"));
            Some(std::thread::spawn(move || {
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("see");
                if let Some(app) = &target_app {
                    cmd.args(["--app", app]);
                }
                cmd.args(["--", &question]);
                let message = match cmd.output() {
                    Ok(out) if out.status.success() => {
                        let answer = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                        if answer.is_empty() {
                            "No visual answer returned.".to_owned()
                        } else {
                            answer.chars().take(240).collect()
                        }
                    }
                    Ok(out) => {
                        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                        format!(
                            "Vision failed: {}",
                            err.chars().take(180).collect::<String>()
                        )
                    }
                    Err(error) => format!("Failed to start vision: {error}"),
                };
                let _ = crate::notify::send_notification("Compuse Vision", &message);
                compuse_windows::tts::speak_async(&message);
            }))
        }
        crate::mode::ExecutionMode::Background | crate::mode::ExecutionMode::Foreground => {
            let target_app = explicit_app.or(active_app);
            let mode_arg = mode.as_str().to_owned();
            if let Some(app) = target_app {
                let _ = crate::notify::send_notification(
                    "Compuse",
                    &format!("Running ({mode_arg}) on {app}: {body}"),
                );
                Some(std::thread::spawn(move || {
                    let Ok(exe) = std::env::current_exe() else {
                        return;
                    };
                    let mut cmd = std::process::Command::new(exe);
                    cmd.args(["run", "--app", &app, "--mode", &mode_arg, "--gui-confirm"]);
                    if let Some(dir) = data_directory() {
                        cmd.arg("--memory").arg(dir.join("memory.json"));
                    }
                    cmd.args(["--", &body]);
                    let outcome = match cmd.output() {
                        Ok(out) if out.status.success() => format!("Done on {app}: {body}"),
                        Ok(_) => format!("Stopped on {app}: {body}"),
                        Err(error) => format!("Failed to start: {error}"),
                    };
                    let _ = crate::notify::send_notification("Compuse", &outcome);
                }))
            } else {
                let _ = crate::notify::send_notification(
                    "Compuse",
                    "Prefix with app.exe: task (no foreground window detected)",
                );
                None
            }
        }
    }
}

#[cfg(windows)]
fn spawn_voice_command() {
    std::thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let _ = std::process::Command::new(exe).arg("voice").output();
    });
}

#[cfg(windows)]
fn spawn_panel_voice(
    panel: &Arc<compuse_windows::panel::CompanionPanel>,
    tx: std::sync::mpsc::Sender<String>,
    listening: &Arc<AtomicBool>,
    stop: &Arc<AtomicBool>,
) {
    if listening.load(Ordering::SeqCst) {
        stop.store(true, Ordering::SeqCst);
        panel.set_status("Transcribing...");
        return;
    }
    listening.store(true, Ordering::SeqCst);
    stop.store(false, Ordering::SeqCst);
    let panel = Arc::clone(panel);
    let listening = Arc::clone(listening);
    let stop = Arc::clone(stop);
    std::thread::spawn(move || {
        compuse_windows::tts::stop_speaking();
        panel.set_status("Listening… (click mic to stop)");
        let wav = match compuse_windows::voice::record_wav_with_stop(
            15_000,
            compuse_windows::voice::VadConfig::default(),
            &stop,
            |_| {},
        ) {
            Ok(wav) => wav,
            Err(error) => {
                listening.store(false, Ordering::SeqCst);
                panel.append_line("Voice", &format!("Microphone capture failed: {error}"));
                panel.set_status("Ready");
                return;
            }
        };
        listening.store(false, Ordering::SeqCst);
        let status = match crate::voice::active_local_asr_label() {
            Some(label) => format!("Transcribing ({label})..."),
            None => "Transcribing...".to_owned(),
        };
        panel.set_status(&status);
        match crate::voice::transcribe_wav_offline(&wav) {
            Ok(transcript) => {
                let _ = tx.send(transcript);
            }
            Err(error) => {
                panel.append_line("Voice", &format!("Could not transcribe: {error}"));
                panel.set_status("Ready");
            }
        }
    });
}

#[cfg(windows)]
fn safe_open_apps_for_run(primary: &str) -> Vec<String> {
    const BLOCKED: &[&str] = &[
        "compuse.exe",
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "windowsterminal.exe",
        "wt.exe",
        "conhost.exe",
        "regedit.exe",
        "credentialuibroker.exe",
        "consent.exe",
        "lockapp.exe",
        "1password.exe",
        "keepass.exe",
        "keepassxc.exe",
        "bitwarden.exe",
        "sechealthui.exe",
    ];
    let mut apps = vec![primary.to_owned()];
    for win in compuse_windows::desktop::list_windows() {
        let lower = win.image_name.to_lowercase();
        if BLOCKED.contains(&lower.as_str()) {
            continue;
        }
        if !apps
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&win.image_name))
        {
            apps.push(win.image_name);
        }
        if apps.len() >= 12 {
            break;
        }
    }
    apps
}

#[cfg(windows)]
fn try_instant_desktop_intent(
    trimmed: &str,
    panel: &Arc<compuse_windows::panel::CompanionPanel>,
) -> bool {
    let lower = trimmed.trim().to_lowercase();
    if let Some(query) = lower
        .strip_prefix("search youtube for ")
        .or_else(|| lower.strip_prefix("youtube search "))
        .or_else(|| {
            lower
                .strip_prefix("play ")
                .filter(|_| lower.contains("on youtube"))
        })
    {
        let cleaned = query
            .trim()
            .trim_end_matches("on youtube")
            .trim()
            .replace(' ', "+");
        if !cleaned.is_empty() {
            let url = format!("https://www.youtube.com/results?search_query={cleaned}");
            if compuse_windows::desktop::open_url_in_default_browser(&url) {
                panel.append_line("Compuse", &format!("Opened YouTube search: {url}"));
                panel.set_status("Ready");
                return true;
            }
        }
    }
    if (lower == "open youtube" || lower == "go to youtube")
        && compuse_windows::desktop::open_url_in_default_browser("https://www.youtube.com")
    {
        panel.append_line("Compuse", "Opened YouTube.");
        panel.set_status("Ready");
        return true;
    }
    if let Some(target) = lower
        .strip_prefix("open ")
        .or_else(|| lower.strip_prefix("switch to "))
    {
        let target = target.trim().trim_end_matches('.');
        let mapped: Option<(&str, &str)> = match target {
            "calculator" | "calc" => Some(("calculatorapp.exe", "calc.exe")),
            "notepad" => Some(("notepad.exe", "notepad.exe")),
            "chrome" | "google chrome" | "browser" => Some(("chrome.exe", "chrome.exe")),
            "file explorer" | "explorer" | "files" => Some(("explorer.exe", "explorer.exe")),
            "settings" => Some(("systemsettings.exe", "ms-settings:")),
            "whatsapp" => Some(("whatsapp.root.exe", "")),
            "spotify" => Some(("spotify.exe", "spotify:")),
            _ => None,
        };
        if let Some((image, launch)) = mapped {
            if let Some(win) = compuse_windows::desktop::find_window(image) {
                let _ = compuse_windows::desktop::activate_window(win.hwnd);
                panel.append_line("Compuse", &format!("Switched to {}.", win.title));
                panel.set_status("Ready");
                return true;
            }
            if !launch.is_empty() {
                let _ = std::process::Command::new("cmd")
                    .args(["/C", "start", "", launch])
                    .spawn();
                panel.append_line("Compuse", &format!("Launching {target}…"));
                panel.set_status("Ready");
                return true;
            }
        }
    }
    false
}

#[cfg(any(windows, test))]
#[derive(Default)]
struct PanelConversation {
    turns: BTreeMap<u64, (String, String)>,
    next_id: u64,
}

#[cfg(any(windows, test))]
impl PanelConversation {
    fn begin(&mut self, user: &str) -> ((u64, String), Option<String>) {
        let context = (!self.turns.is_empty()).then(|| {
            let history: Vec<_> = self.turns.values().collect();
            serde_json::to_string(&history).expect("conversation serializes")
        });
        let id = self.next_id;
        self.next_id += 1;
        ((id, user.chars().take(512).collect()), context)
    }

    fn complete(&mut self, (id, user): (u64, String), reply: &str) {
        self.turns
            .insert(id, (user, reply.chars().take(512).collect()));
        if self.turns.len() > 5 {
            self.turns.pop_first();
        }
    }
}

#[cfg(windows)]
fn add_panel_context(command: &mut std::process::Command, context: Option<&str>) {
    if let Some(context) = context {
        command.arg("--conversation-context").arg(context);
    }
}

#[cfg(windows)]
struct PanelRun {
    id: usize,
    stop: Arc<AtomicBool>,
    worker: std::thread::JoinHandle<()>,
}

#[cfg(windows)]
fn dispatch_panel_input(
    raw: &str,
    active_app: Option<String>,
    selected_mode: compuse_windows::panel::PanelMode,
    panel: &Arc<compuse_windows::panel::CompanionPanel>,
    conversation: &Arc<Mutex<PanelConversation>>,
    active_run: &mut Option<PanelRun>,
) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    panel.append_line("You", trimmed);
    let lower_cmd = trimmed.to_lowercase();
    if matches!(
        lower_cmd.as_str(),
        "stop" | "cancel" | "hands off" | "never mind" | "nevermind" | "i'll take it"
    ) {
        if let Some(run) = active_run.as_ref()
            && !run.worker.is_finished()
            && !run.stop.swap(true, Ordering::AcqRel)
        {
            panel.set_run(None);
            panel.append_line("Compuse", "Yielded control — stopping active run.");
        } else {
            panel.append_line("Compuse", "No active run to stop.");
        }
        return;
    }
    if trimmed.eq_ignore_ascii_case("setup") || trimmed.eq_ignore_ascii_case("key") {
        panel.append_line(
            "Setup",
            "Options: paste any API key in the dialog, OR type `provider: claude-cli`, `provider: codex-cli`, `provider: gemini-cli` ($0 existing sub), or `provider: local-tiny` (<2GB private local).",
        );
        prompt_and_save_api_key();
        return;
    }
    if trimmed.eq_ignore_ascii_case("modes") || trimmed.eq_ignore_ascii_case("help") {
        panel.append_line(
            "Modes",
            "Auto (smart) | Ghost (background, never takes mouse) | Takeover (mouse/keyboard, yields if you move mouse) | Point (highlight only).",
        );
        return;
    }
    if let Some(rest) = trimmed
        .strip_prefix("provider:")
        .or_else(|| trimmed.strip_prefix("brain:"))
    {
        let mut parts = rest.split_whitespace();
        if let Some(provider) = parts.next() {
            let normalized = provider.to_lowercase();
            let model = parts.next();
            if crate::providers::PROVIDERS.contains(&normalized.as_str()) {
                match crate::config::save_default_provider(&normalized, model) {
                    Ok(()) => {
                        let label = model
                            .map_or_else(|| normalized.clone(), |m| format!("{normalized} ({m})"));
                        panel.append_line("Compuse", &format!("Active AI brain set to: {label}"));
                        panel.set_status(&format!("{} · {label}", selected_mode.label()));
                    }
                    Err(error) => panel.append_line("Compuse", &format!("Could not save: {error}")),
                }
            } else {
                panel.append_line(
                    "Compuse",
                    &format!(
                        "Unknown provider `{normalized}`. Try: {}",
                        crate::providers::PROVIDERS.join(", ")
                    ),
                );
            }
            return;
        }
    }
    if trimmed.eq_ignore_ascii_case("commitments") || trimmed.eq_ignore_ascii_case("queue") {
        let summary = format_open_commitments_summary();
        panel.append_line("Commitments", &summary);
        return;
    }
    if let Some(rest) = trimmed
        .strip_prefix("watch:")
        .or_else(|| trimmed.strip_prefix("wait:"))
    {
        let needle = rest.trim().to_owned();
        if !needle.is_empty() {
            spawn_job_watch(needle, active_app, Some(Arc::clone(panel)));
            return;
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("do:")
        .or_else(|| trimmed.strip_prefix("delegate:"))
        && let Ok(index) = rest.trim().parse::<usize>()
    {
        panel.set_status("Delegating commitment...");
        panel.append_line("Compuse", &format!("Delegating commitment #{index}..."));
        delegate_open_commitment(index);
        panel.set_status("Ready");
        return;
    }
    if crate::jarvis::is_jarvis_mission(trimmed) {
        let goal = trimmed.to_owned();
        let panel_bg = Arc::clone(panel);
        let conversation_bg = Arc::clone(conversation);
        let (turn, _) = conversation.lock().unwrap().begin(trimmed);
        panel_bg.set_status("JARVIS orchestrating...");
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            match crate::jarvis::execute_mission(&goal, |speaker, line| {
                panel_bg.append_line(speaker, line);
            }) {
                Ok(summary) => {
                    let ms = started.elapsed().as_millis();
                    panel_bg.append_line(&format!("Jarvis · {ms} ms"), &summary);
                    conversation_bg.lock().unwrap().complete(turn, &summary);
                }
                Err(error) => {
                    let msg = format!("Mission failed: {error}");
                    panel_bg.append_line("Jarvis", &msg);
                    conversation_bg.lock().unwrap().complete(turn, &msg);
                }
            }
            panel_bg.set_status("Ready");
        });
        return;
    }
    if try_instant_desktop_intent(trimmed, panel) {
        return;
    }
    let Some((explicit_app, body)) = compuse_windows::hud::parse_command(trimmed) else {
        return;
    };
    let target_is_fg = match (&explicit_app, &active_app) {
        (Some(exp), Some(act)) => Some(exp.eq_ignore_ascii_case(act)),
        (Some(_), None) => Some(false),
        (None, Some(_)) => Some(true),
        (None, None) => None,
    };
    let mode = crate::mode::select_mode(selected_mode.as_cli_mode(), trimmed, target_is_fg)
        .unwrap_or(crate::mode::ExecutionMode::Foreground);
    let target_app = explicit_app.or(active_app);
    let panel_bg = Arc::clone(panel);
    let conversation_bg = Arc::clone(conversation);

    match mode {
        crate::mode::ExecutionMode::Point => {
            let query = trimmed
                .strip_prefix("point:")
                .map(str::trim)
                .unwrap_or(trimmed)
                .to_owned();
            panel_bg.set_status("Highlighting element...");
            let (turn, context) = conversation.lock().unwrap().begin(trimmed);
            std::thread::spawn(move || {
                if let Ok(exe) = std::env::current_exe() {
                    let mut cmd = std::process::Command::new(exe);
                    cmd.arg("point");
                    if let Some(app) = &target_app {
                        cmd.args(["--app", app]);
                    }
                    add_panel_context(&mut cmd, context.as_deref());
                    cmd.arg("--").arg(&query);
                    let reply = match cmd.output() {
                        Ok(out) if out.status.success() => {
                            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                            if s.is_empty() {
                                format!("Highlighted: {query}")
                            } else {
                                s
                            }
                        }
                        Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                        Err(error) => format!("Point failed: {error}"),
                    };
                    panel_bg.append_line("Compuse", &reply);
                    conversation_bg.lock().unwrap().complete(turn, &reply);
                }
                panel_bg.set_status("Ready");
            });
        }
        crate::mode::ExecutionMode::Vision => {
            let question = trimmed
                .strip_prefix('?')
                .or_else(|| trimmed.strip_prefix("see:"))
                .or_else(|| trimmed.strip_prefix("find:"))
                .map(str::trim)
                .unwrap_or(trimmed)
                .to_owned();
            panel_bg.set_status("Looking at screen...");
            let (turn, context) = conversation.lock().unwrap().begin(trimmed);
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                let message = match std::env::current_exe() {
                    Ok(exe) => {
                        let mut cmd = std::process::Command::new(exe);
                        cmd.arg("see");
                        if let Some(app) = &target_app {
                            cmd.args(["--app", app]);
                        }
                        add_panel_context(&mut cmd, context.as_deref());
                        cmd.arg("--").arg(&question);
                        match cmd.output() {
                            Ok(out) if out.status.success() => {
                                let answer = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                                if answer.is_empty() {
                                    "No visual answer returned.".to_owned()
                                } else {
                                    answer
                                }
                            }
                            Ok(out) => format!(
                                "Vision failed: {}",
                                String::from_utf8_lossy(&out.stderr).trim()
                            ),
                            Err(error) => format!("Failed to start vision: {error}"),
                        }
                    }
                    Err(error) => format!("Failed to locate compuse: {error}"),
                };
                let ms = started.elapsed().as_millis();
                panel_bg.append_line(&format!("Vision · {ms} ms"), &message);
                conversation_bg.lock().unwrap().complete(turn, &message);
                panel_bg.set_status("Ready");
                compuse_windows::tts::speak_async(&message);
            });
        }
        crate::mode::ExecutionMode::Background | crate::mode::ExecutionMode::Foreground => {
            if active_run
                .as_ref()
                .is_some_and(|run| !run.worker.is_finished())
            {
                panel.append_line(
                    "Compuse",
                    "A run is already active. Stop it before starting another.",
                );
                return;
            }
            let mode_arg = mode.as_str().to_owned();
            let Some(app) = target_app else {
                panel.append_line(
                    "Compuse",
                    "Prefix with app.exe: task (no target window detected).",
                );
                return;
            };
            panel_bg.set_status(&format!("Running ({mode_arg}) on {app}..."));
            panel_bg.append_line("Compuse", &format!("Running ({mode_arg}) on {app}: {body}"));
            let (turn, context) = conversation.lock().unwrap().begin(trimmed);
            let id = turn.0 as usize + 1;
            let stop = Arc::new(AtomicBool::new(false));
            let stop_worker = Arc::clone(&stop);
            panel_bg.set_run(Some(id));
            let worker = std::thread::spawn(move || {
                let started = std::time::Instant::now();
                let outcome = match std::env::current_exe() {
                    Ok(exe) => {
                        let mut cmd = std::process::Command::new(exe);
                        cmd.arg("run");
                        for allowed in safe_open_apps_for_run(&app) {
                            cmd.args(["--app", &allowed]);
                        }
                        cmd.args([
                            "--mode",
                            &mode_arg,
                            "--gui-confirm",
                            "--stream",
                            "--panel-run",
                            "--vision-first",
                        ]);
                        if let Some(dir) = data_directory() {
                            cmd.arg("--memory").arg(dir.join("memory.json"));
                        }
                        add_panel_context(&mut cmd, context.as_deref());
                        cmd.arg("--");
                        cmd.arg(&body);
                        match stream_run(
                            cmd,
                            &stop_worker,
                            || {
                                (mode == crate::mode::ExecutionMode::Background)
                                    .then(|| compuse_windows::desktop::find_window(&app))
                                    .flatten()
                                    .map(|window| {
                                        compuse_windows::desktop::BackgroundSession::enter_for_child(
                                            window.hwnd,
                                        )
                                    })
                            },
                            |line| panel_bg.append_line("Run", line),
                        ) {
                            Ok(PanelRunResult::Finished(outcome)) => format!("{app}: {outcome}"),
                            Ok(PanelRunResult::StoppedBeforeStart) => {
                                format!("{app}: stopped before launch; no action taken")
                            }
                            Ok(PanelRunResult::Terminated) => format!(
                                "{app}: indeterminate — stopped; previous actions may have taken effect"
                            ),
                            Err(reason) => format!("Run on {app}: {reason}"),
                        }
                    }
                    Err(error) => format!("Failed to locate compuse: {error}"),
                };
                let ms = started.elapsed().as_millis();
                panel_bg.append_line(&format!("Compuse · {ms} ms"), &outcome);
                conversation_bg.lock().unwrap().complete(turn, &outcome);
                panel_bg.set_run(None);
                panel_bg.set_status("Ready");
                compuse_windows::tts::speak_async(&outcome);
            });
            *active_run = Some(PanelRun { id, stop, worker });
        }
    }
}

#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
enum PanelRunResult {
    Finished(compuse_contracts::OperationOutcome),
    StoppedBeforeStart,
    Terminated,
}

#[cfg(windows)]
fn stream_run<T>(
    mut command: std::process::Command,
    stop: &AtomicBool,
    prepare: impl FnOnce() -> T,
    mut publish: impl FnMut(&str) + Send,
) -> Result<PanelRunResult, &'static str> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    if stop.load(Ordering::Acquire) {
        return Ok(PanelRunResult::StoppedBeforeStart);
    }
    let _cleanup = prepare();
    if stop.load(Ordering::Acquire) {
        return Ok(PanelRunResult::StoppedBeforeStart);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "could not start the run process")?;
    let stdout = child.stdout.take().expect("piped stdout");
    let mut control = child.stdin.take();
    std::thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let mut outcome = None;
            for line in BufReader::new(stdout).lines() {
                let line = line?;
                if let Some(value) = line.strip_prefix("outcome: ") {
                    outcome = value.parse().ok();
                } else if line.starts_with("step ") {
                    publish(&line);
                }
            }
            Ok::<_, std::io::Error>(outcome)
        });
        let mut stop_deadline = None;
        let (status, terminated) = loop {
            match child.try_wait() {
                Ok(Some(status)) => break (Ok(status), false),
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break (Err(error), false);
                }
            }
            if stop.load(Ordering::Acquire) {
                let deadline = stop_deadline.get_or_insert_with(|| {
                    drop(control.take());
                    Instant::now() + Duration::from_secs(2)
                });
                if Instant::now() >= *deadline {
                    match child.kill() {
                        Ok(()) => break (child.wait(), true),
                        Err(error) => match child.try_wait() {
                            Ok(Some(status)) => break (Ok(status), false),
                            _ => break (Err(error), false),
                        },
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let status = status.map_err(|_| "could not wait for the run process")?;
        if terminated {
            return Ok(PanelRunResult::Terminated);
        }
        let outcome = reader
            .join()
            .map_err(|_| "could not read run updates")?
            .map_err(|_| "could not read run updates")?;
        panel_run_outcome(status.success(), outcome).map(PanelRunResult::Finished)
    })
}

#[cfg(any(windows, test))]
fn panel_run_outcome(
    success: bool,
    outcome: Option<compuse_contracts::OperationOutcome>,
) -> Result<compuse_contracts::OperationOutcome, &'static str> {
    if !success {
        return Err("the run process exited with an error");
    }
    outcome.ok_or("the run process did not report an outcome")
}

#[cfg(windows)]
fn foreground_non_compuse_app() -> Option<String> {
    compuse_windows::desktop::list_windows()
        .into_iter()
        .find(|win| win.is_foreground && !win.image_name.eq_ignore_ascii_case("compuse.exe"))
        .map(|win| win.image_name)
}

#[cfg(windows)]
pub fn run_tray_daemon() -> Result<(), String> {
    let (handle, rx) =
        compuse_windows::tray::TrayHandle::start("Compuse — Ctrl+Alt+Space (Companion Panel)")
            .map_err(|error| format!("could not start Windows tray icon: {error}"))?;
    let (panel_raw, panel_rx) = compuse_windows::panel::CompanionPanel::start()
        .map_err(|error| format!("could not start Companion Panel: {error}"))?;
    let panel = Arc::new(panel_raw);
    let conversation = Arc::new(Mutex::new(PanelConversation::default()));
    let mut active_run = None;
    let mut selected_mode = compuse_windows::panel::PanelMode::Auto;
    let (voice_tx, voice_rx) = std::sync::mpsc::channel::<String>();
    let voice_listening = Arc::new(AtomicBool::new(false));
    let voice_stop = Arc::new(AtomicBool::new(false));
    crate::voice::warm_local_asr_async();
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopped);
    let _ = ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst));
    let _ = crate::notify::send_notification(
        "Compuse Ready",
        "Press Ctrl+Alt+Space (Floating Pill) or Ctrl+Alt+V (Voice).",
    );
    if !crate::config::has_any_api_key() && crate::config::load_config().default_provider.is_none()
    {
        panel.open_setup();
    } else {
        panel.show();
    }
    let mut last_active_app: Option<String> = foreground_non_compuse_app();
    while !stopped.load(Ordering::SeqCst) {
        if let Some(app) = foreground_non_compuse_app() {
            last_active_app = Some(app);
        }
        while let Ok(transcript) = voice_rx.try_recv() {
            let target = foreground_non_compuse_app().or_else(|| last_active_app.clone());
            dispatch_panel_input(
                &transcript,
                target,
                selected_mode,
                &panel,
                &conversation,
                &mut active_run,
            );
        }
        while let Ok(event) = panel_rx.try_recv() {
            match event {
                compuse_windows::panel::PanelEvent::Submit(text) => {
                    let target = foreground_non_compuse_app().or_else(|| last_active_app.clone());
                    dispatch_panel_input(
                        &text,
                        target,
                        selected_mode,
                        &panel,
                        &conversation,
                        &mut active_run,
                    );
                }
                compuse_windows::panel::PanelEvent::Voice => {
                    spawn_panel_voice(&panel, voice_tx.clone(), &voice_listening, &voice_stop);
                }
                compuse_windows::panel::PanelEvent::SeeScreen => {
                    let target = foreground_non_compuse_app().or_else(|| last_active_app.clone());
                    dispatch_panel_input(
                        "? describe what is on this screen",
                        target,
                        compuse_windows::panel::PanelMode::Auto,
                        &panel,
                        &conversation,
                        &mut active_run,
                    );
                }
                compuse_windows::panel::PanelEvent::Commitments => {
                    let summary = format_open_commitments_summary();
                    panel.append_line("Commitments", &summary);
                }
                compuse_windows::panel::PanelEvent::ConfigureKey => {
                    panel.open_setup();
                }
                compuse_windows::panel::PanelEvent::SaveKey(raw_key) => {
                    match crate::config::save_detected_key(&raw_key) {
                        Ok(provider) => {
                            panel.append_line(
                                "Compuse",
                                &format!(
                                    "Saved {provider} API key securely with Windows DPAPI encryption."
                                ),
                            );
                            panel.set_status(&format!("Ready · {provider}"));
                        }
                        Err(error) => {
                            panel.append_line("Compuse", &format!("Could not save key: {error}"));
                        }
                    }
                }
                compuse_windows::panel::PanelEvent::SetMode(mode) => {
                    selected_mode = mode;
                    panel.set_status(&format!("Mode: {}", mode.label()));
                    panel.append_line("Mode", mode.description());
                }
                compuse_windows::panel::PanelEvent::StopRun(id) => {
                    if let Some(run) = active_run.as_ref().filter(|run| run.id == id)
                        && !run.worker.is_finished()
                        && !run.stop.swap(true, Ordering::AcqRel)
                    {
                        panel.set_run(None);
                        panel.append_line("Run", "Stopping…");
                    }
                }
            }
        }
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(compuse_windows::tray::TrayEvent::PromptCommand) => {
                compuse_windows::tts::stop_speaking();
                if let Some(app) = foreground_non_compuse_app() {
                    last_active_app = Some(app);
                }
                panel.toggle();
            }
            Ok(compuse_windows::tray::TrayEvent::ShowStatus) => {
                let summary = format_open_commitments_summary();
                panel.append_line("Status", &summary);
                panel.show();
                let _ = crate::notify::send_notification("Compuse", &summary);
            }
            Ok(compuse_windows::tray::TrayEvent::TogglePause) => {
                let _ = crate::notify::send_notification(
                    "Compuse",
                    "Tray companion active (start `compuse companion watch --tray` to toggle screen watching).",
                );
            }
            Ok(compuse_windows::tray::TrayEvent::VoiceCommand) => {
                spawn_panel_voice(&panel, voice_tx.clone(), &voice_listening, &voice_stop);
            }
            Ok(compuse_windows::tray::TrayEvent::ConfigureKey) => {
                prompt_and_save_api_key();
            }
            Ok(compuse_windows::tray::TrayEvent::Quit) => {
                stopped.store(true, Ordering::SeqCst);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some(run) = active_run {
        run.stop.store(true, Ordering::Release);
        let _ = run.worker.join();
    }
    handle.stop();
    Ok(())
}

#[cfg(target_os = "macos")]
fn mac_job_watch(needle: &str, timeout: Duration, poll: Duration) -> Result<String, String> {
    if needle.is_empty() {
        return Err("Enter text after watch:.".to_owned());
    }
    let mut backend = compuse_macos::MacBackend::attach_frontmost()
        .map_err(|error| format!("Cannot watch the front app: {error}"))?;
    let folded = needle.to_lowercase();
    let deadline = Instant::now() + timeout;
    loop {
        if backend.watch_matches(&folded) {
            return Ok(format!("Detected \"{needle}\"!"));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!("Timed out waiting for \"{needle}\"."));
        }
        std::thread::sleep(poll.min(remaining));
    }
}

#[cfg(target_os = "macos")]
pub fn run_tray_daemon() -> Result<(), String> {
    if !compuse_macos::capture::request_access() {
        eprintln!("Grant Screen Recording access in System Settings, then restart compuse tray.");
    }
    compuse_macos::panel::run(|question| {
        if let Some(needle) = compuse_macos::panel::job_watch_query(&question) {
            let result = mac_job_watch(
                needle,
                Duration::from_secs(600),
                Duration::from_millis(1500),
            );
            if let Ok(message) = &result {
                let _ = crate::notify::send_notification("Compuse Watch", message);
                let _ = compuse_macos::tts::speak(message);
            }
            return result;
        }
        crate::vision::ask_mac_window(
            &Arguments {
                command: "see".to_owned(),
                options: Default::default(),
                positional: vec![question],
            },
            false,
        )
    })
    .map_err(|error| error.to_string())
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn run_tray_daemon() -> Result<(), String> {
    Err("compuse tray requires Windows or macOS".to_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use compuse_companion::{AttentionPolicy, Author, Clock, Companion, Observation, SourceKind};

    use super::{follow, follow_with_hooks, render};

    #[test]
    fn panel_run_reports_safe_process_failure_reasons() {
        use compuse_contracts::OperationOutcome::Refused;

        assert_eq!(super::panel_run_outcome(true, Some(Refused)), Ok(Refused));
        assert_eq!(
            super::panel_run_outcome(false, Some(Refused)),
            Err("the run process exited with an error")
        );
        assert_eq!(
            super::panel_run_outcome(true, None),
            Err("the run process did not report an outcome")
        );
    }

    #[cfg(windows)]
    #[test]
    fn panel_stop_terminates_and_reaps_the_streaming_child() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let stop = AtomicBool::new(false);
        let mut command = std::process::Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Write-Output 'step 1: started'; Start-Sleep -Seconds 10; Write-Output 'outcome: committed'",
        ]);
        struct Restore<'a>(&'a AtomicBool);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let restored = AtomicBool::new(false);
        assert_eq!(
            super::stream_run(
                command,
                &stop,
                || Restore(&restored),
                |_| stop.store(true, Ordering::Release)
            ),
            Ok(super::PanelRunResult::Terminated)
        );
        assert!(restored.load(Ordering::Acquire));
    }

    #[cfg(windows)]
    #[test]
    fn panel_stop_lets_the_child_finish_cleanup_before_reporting_its_outcome() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let stop = AtomicBool::new(false);
        let mut command = std::process::Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Write-Output 'step 1: started'; $null = [Console]::In.ReadLine(); Write-Output 'outcome: refused'",
        ]);
        assert_eq!(
            super::stream_run(
                command,
                &stop,
                || (),
                |_| stop.store(true, Ordering::Release)
            ),
            Ok(super::PanelRunResult::Finished(
                compuse_contracts::OperationOutcome::Refused
            ))
        );
    }

    #[cfg(windows)]
    #[test]
    fn panel_stop_before_spawn_does_not_launch_a_child() {
        let stop = std::sync::atomic::AtomicBool::new(true);
        let command = std::process::Command::new("not-a-valid-compuse-command");
        assert_eq!(
            super::stream_run(command, &stop, || (), |_| panic!("unexpected progress")),
            Ok(super::PanelRunResult::StoppedBeforeStart)
        );
    }

    #[test]
    fn panel_context_keeps_five_completed_turns_and_omits_unfinished_replies() {
        let mut conversation = super::PanelConversation::default();
        let (one, _) = conversation.begin("one");
        conversation.complete(one, "first");
        let (two, _) = conversation.begin("two");
        let (three, _) = conversation.begin("three");
        conversation.complete(three, "third");
        let (four, context) = conversation.begin("four");
        assert_eq!(
            context.as_deref(),
            Some(r#"[["one","first"],["three","third"]]"#)
        );
        conversation.complete(two, "second");
        conversation.complete(four, "fourth");
        let (five, _) = conversation.begin("five");
        conversation.complete(five, "fifth");
        let (six, _) = conversation.begin("six");
        conversation.complete(six, "sixth");
        let (_, context) = conversation.begin("seven");
        assert_eq!(
            context.as_deref(),
            Some(
                r#"[["two","second"],["three","third"],["four","fourth"],["five","fifth"],["six","sixth"]]"#
            )
        );
    }

    #[test]
    fn paused_watch_drops_observations_without_nudging() {
        let (out, observations) = mpsc::channel();
        out.send(Observation::new(
            1_796_029_200_000,
            SourceKind::Screen,
            "slack.exe",
            "dm-priya",
            Author::Unknown,
            "Security alert: new sign-in to your account from Lisbon",
        ))
        .unwrap();
        drop(out);
        let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
        let mut shown = Vec::new();
        let stats = follow_with_hooks(
            &observations,
            &mut companion,
            &|| true,
            &|| true,
            &|| 1_796_029_201_000,
            &mut |_| {},
            &mut |intervention| shown.push(render(intervention)),
        );
        assert_eq!(stats.observations, 0);
        assert_eq!(stats.items, 0);
        assert!(shown.is_empty());
    }

    #[test]
    fn followed_observations_become_items_and_nudges() {
        let (out, observations) = mpsc::channel();
        out.send(Observation::new(
            1_796_029_200_000,
            SourceKind::Screen,
            "slack.exe",
            "dm-priya",
            Author::Unknown,
            "Security alert: new sign-in to your account from Lisbon",
        ))
        .unwrap();
        drop(out);
        let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
        let mut shown = Vec::new();
        let stats = follow(
            &observations,
            &mut companion,
            &|| true,
            &|| 1_796_029_201_000,
            &mut |intervention| shown.push(render(intervention)),
        );
        assert_eq!(stats.observations, 1);
        assert_eq!(stats.items, 1);
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert!(shown[0].starts_with("[now] "), "{}", shown[0]);
    }
}
