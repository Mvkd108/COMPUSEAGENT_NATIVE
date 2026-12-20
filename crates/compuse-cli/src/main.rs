mod args;
mod cli_planner;
mod companion;
mod config;
mod jarvis;
mod mcp_server;
mod mode;
mod notify;
mod providers;
mod report;
mod routines;
mod sessions;
mod setup;
mod storage;
mod vision;
mod voice;
#[cfg(windows)]
mod voice_live;
mod watch;

use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use args::Arguments;
use compuse_agent::{
    Backend, ConfirmationRequest, Confirmer, Engine, ObservationBudget, Policy, RecipeBook,
    RunLimits, Snapshot, SnapshotId,
};
use compuse_eval::{
    OraclePlanner, SuiteReport, Task, run_suite_with_memory, run_suite_with_options, suite,
};

const USAGE: &str = "compuse: computer-use agent

USAGE:
  compuse run --app <name> [--app ...] [--mode auto|background|foreground|vision|point] [--gui-confirm] [backend options] [provider options] [--max-steps N] [--memory FILE] [--json FILE] \"task\"
      Run a task. Apps are named by executable (notepad.exe, textedit); web pages by host (web:example.com).
  compuse snapshot [backend options]
      Print what the model would see.
  compuse eval [provider options] [--task ID ...] [--passes N] [--memory FILE] [--json FILE]
      Score a planner on the simulated task suite. --provider oracle runs the reference solution.
      --passes repeats the suite with one shared memory to measure replay.

MCP TOOLS (compuse run):
  --mcp \"COMMAND ARGS\"     give the agent the tools of a stdio MCP server (repeatable; split on spaces)
  --trust-mcp NAME          use that server's own risk hints (NAME is the command's file name)
  --read-only-tool S.T      run tool T of server S without asking; every other tool asks first

MEMORY:
  --memory FILE   remember each committed task as a recipe in FILE and replay it next time
                  without calling the model. Recipes contain the task and typed text; the
                  file stays on this machine and is written readable by you only.
  compuse point [--app APP] [--ms N] \"which element?\"
      Locate a UI element via UIA + model and draw a click-through highlight box over it on screen.
  compuse see [--app APP] [--provider fireworks|openai|ollama] [--model M] [--width N] [--zoom X,Y] \"question\"
      Capture the active or named window in memory and ask a multimodal model (defaults to Fireworks deepseek-v4p1-flash).
      On macOS, focus the target window and optionally crop it around normalized coordinates (0–1000).
  compuse voice [--live | --offline | --fireworks] [--seconds N] [--dry-run]
      Route a spoken command using offline recognition by default; --live uses OpenAI Realtime, --fireworks uses Fireworks Whisper.
  compuse jarvis [--quiet] \"<mission>\"
      Plan and run a spatial multi-app workspace or news/screen briefing mission.
  compuse config show | set-key <provider> | startup on|off
      Manage provider keys (DPAPI on Windows, Keychain on macOS) and Windows startup registration.
  compuse routines list | discover | export <file> | import <file> [--memory FILE]
      List learned 0 ms routines, discover recurring workflows, or share redacted recipe packs.
  compuse setup
      Verify provider keys, Windows DPAPI encryption, live UIA snapshot, and agent hooks.
  compuse tray
      Show the Windows tray or macOS menu-bar item and open the floating panel with Ctrl+Alt/Option+Space.
  compuse windows
      List open desktop windows (Windows, Linux) with app image name, PID, and title.
  compuse tasks
      List the evaluation tasks.
  compuse sessions [--format json]
      Show agent sessions that need you, most urgent first.
  compuse hook claude|codex
      Record an agent event (called by Claude Code hooks or Codex notify; silent, always exits 0).
  compuse hook --config claude|codex
      Print the configuration to add to Claude Code or Codex so they report to compuse.

  compuse companion day FILE...
      Score the companion on scripted days (see crates/compuse-companion/days).
  compuse companion watch [--minutes N] [--delay S] [--utc-offset MINUTES] [--persist] [--world FILE] [--notify] [--tray]
      Watch the window you focus (Windows) or the app you bring to the front (macOS),
      after you agree, and print what needs you: requests, promises, questions, deadlines.
      Password fields are never read. --persist saves redacted state (DPAPI on Windows, Keychain on macOS).
      --tray adds a Windows taskbar indicator with Ctrl+Alt+P pause/resume and Ctrl+Alt+S status.
  compuse delegate [--to claude|codex] --goal \"...\" [--from NAME] [--file F] [--link URL]
                   [--context TEXT] [--folder DIR] [--allow-tool T] [--budget USD] [--model M]
                   [--timeout-minutes N] [--prepare] [--dry-run]
      Hand a task to your own Claude Code or Codex, headless, in a private job folder.
      It drafts only: anything that would need permission is denied. Asks before starting.
  compuse mcp
      Run the packed stdio MCP server (apps + computer) for external coding agents.
  compuse mcp tools [--trust] -- SERVER COMMAND...
      List an MCP server's tools and the risk compuse assigns each.
  compuse mcp call --tool NAME [--args JSON] [--trust] [--read-only TOOL] [--deny TOOL] -- SERVER COMMAND...
      Call one tool. Anything but a read-only tool asks for confirmation first.
  compuse mcp serve [--world FILE]
      Expose compuse's local switchboard and companion memory as a stdio MCP server for Claude Code and Codex.

BACKEND OPTIONS:
  --backend windows|macos|linux|browser   (default: the current desktop)
  windows, macos, linux: --delay S   attach to the window or app in front after S seconds (default 3)
  browser: --cdp URL          Chrome DevTools endpoint (default http://127.0.0.1:9222)
           --url URL          navigate the first page there before starting

PROVIDER OPTIONS:
  --provider anthropic|openai|deepseek|fireworks|local-tiny|ollama|vllm|oracle   (default anthropic; local-tiny uses sub-1GB Ollama qwen3:0.6b with a 16-item shortlist)
  --model NAME   --effort low|medium|high|xhigh|max   --base-url URL
  --fallback-provider PROVIDER   --fallback-model NAME   (escalate from cheap primary to frontier fallback)
  --vision-model NAME            (route vision/screenshot steps to a high-precision model; fireworks defaults to qwen4-max)
  Credentials: ANTHROPIC_API_KEY or ANTHROPIC_AUTH_TOKEN, OPENAI_API_KEY, DEEPSEEK_API_KEY, FIREWORKS_API_KEY, VLLM_API_KEY.
";

struct TerminalConfirmer {
    cancelled: Arc<AtomicBool>,
    gui: bool,
}

impl Confirmer for TerminalConfirmer {
    fn confirm(&mut self, request: &ConfirmationRequest<'_>) -> bool {
        let target = match (request.target_role, request.target_name) {
            (Some(role), Some(name)) => format!(" on {} {:?}", role.as_str(), name),
            _ => String::new(),
        };
        let detail = request
            .detail
            .map(|detail| format!(" ({})", companion::printable(detail)))
            .unwrap_or_default();
        #[cfg(windows)]
        let prompt = format!(
            "Allow {} action in {}?\n\n{}{}{}",
            request.risk.as_str(),
            request.application,
            request.command.kind(),
            companion::printable(&target),
            detail
        );
        #[cfg(windows)]
        if self.gui {
            if self.cancelled.load(Ordering::SeqCst) {
                return false;
            }
            if request.risk == compuse_agent::Risk::Credential {
                return compuse_windows::handoff::execute_login_handoff(request.application);
            }
            return compuse_windows::desktop::confirm_dialog("Compuse — Confirm Action", &prompt);
        }
        #[cfg(target_os = "macos")]
        if self.gui && request.risk == compuse_agent::Risk::Credential {
            return !self.cancelled.load(Ordering::SeqCst)
                && compuse_macos::handoff::execute_login_handoff(
                    request.application,
                    request.command.kind(),
                )
                && !self.cancelled.load(Ordering::SeqCst);
        }
        let _ = self.gui;
        eprint!(
            "\nConfirm {} action in {}: {}{}{}? [y/N] ",
            request.risk.as_str(),
            request.application,
            request.command.kind(),
            companion::printable(&target),
            detail
        );
        let _ = std::io::stderr().flush();
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer).is_ok()
            && !self.cancelled.load(Ordering::SeqCst)
            && matches!(answer.trim(), "y" | "Y" | "yes" | "Yes")
    }
}

fn limits(arguments: &Arguments) -> Result<RunLimits, String> {
    let mut limits = RunLimits::default();
    if let Some(steps) = arguments.number("max-steps")? {
        limits.max_steps =
            usize::try_from(steps).map_err(|_| "--max-steps is too large".to_owned())?;
    }
    Ok(limits)
}

fn write_json(arguments: &Arguments, value: &serde_json::Value) -> Result<(), String> {
    if let Some(path) = arguments.value("json") {
        let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
        std::fs::write(path, format!("{text}\n"))
            .map_err(|error| format!("could not write {path}: {error}"))?;
    }
    Ok(())
}

fn eval(arguments: &Arguments) -> Result<(), String> {
    let wanted = arguments.values("task");
    let tasks: Vec<Task> = suite()
        .into_iter()
        .filter(|task| wanted.is_empty() || wanted.iter().any(|id| id == task.id))
        .collect();
    if tasks.is_empty() {
        return Err("no task matches --task; run `compuse tasks`".to_owned());
    }
    let limits = limits(arguments)?;
    let passes = arguments.number("passes")?.unwrap_or(1).max(1);
    let mut memory = load_memory(arguments)?;
    let mut reports = Vec::new();
    for _ in 0..passes {
        let mut book = memory.take().unwrap_or_default();
        let report = if arguments.value("provider") == Some("oracle") {
            run_suite_with_memory(
                "oracle",
                &tasks,
                &mut |task: &Task| OraclePlanner::new(task.id),
                limits,
                &mut book,
            )
        } else {
            let choice = providers::choose(arguments)?;
            run_suite_with_options(
                &choice.label,
                &tasks,
                &mut |_: &Task| choice.planner(),
                limits,
                &mut book,
                choice.compact_shortlist,
            )
        };
        if passes > 1 || arguments.value("memory").is_some() {
            memory = Some(book);
        }
        print_suite(&report);
        reports.push(report);
    }
    save_memory(arguments, memory.as_ref())?;
    let value = if reports.len() == 1 {
        serde_json::to_value(&reports[0])
    } else {
        serde_json::to_value(&reports)
    };
    write_json(arguments, &value.map_err(|error| error.to_string())?)
}

fn load_memory(arguments: &Arguments) -> Result<Option<RecipeBook>, String> {
    arguments
        .value("memory")
        .map(|path| {
            storage::load_recipes(std::path::Path::new(path))
                .map_err(|error| format!("could not read memory {path}: {error}"))
        })
        .transpose()
}

fn save_memory(arguments: &Arguments, memory: Option<&RecipeBook>) -> Result<(), String> {
    match (arguments.value("memory"), memory) {
        (Some(path), Some(book)) => storage::save_recipes(book, std::path::Path::new(path))
            .map_err(|error| format!("could not write memory {path}: {error}")),
        _ => Ok(()),
    }
}

fn print_suite(report: &SuiteReport) {
    println!("planner: {}", report.planner);
    for task in &report.tasks {
        println!(
            "{:<24} {:<5} {:<13} calls {:>2}  memory {:>2}  rejected {:>2}  confirmations {}  tokens {}/{}  {:.0} ms",
            task.id,
            if task.succeeded { "PASS" } else { "FAIL" },
            task.outcome,
            task.planner_calls,
            task.memory_steps,
            task.rejected_plans,
            task.confirmations_requested,
            task.input_tokens,
            task.output_tokens,
            task.wall_ms
        );
    }
    println!(
        "success_rate {:.1}%  mean planner calls {:.2}  memory steps {}  tokens in {} out {}  wall {:.0} ms",
        report.success_rate * 100.0,
        report.mean_planner_calls,
        report.total_memory_steps,
        report.total_input_tokens,
        report.total_output_tokens,
        report.total_wall_ms
    );
}

fn backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let default_backend = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "browser"
    };
    match arguments.value("backend").unwrap_or(default_backend) {
        "browser" => {
            let endpoint = arguments.value("cdp").unwrap_or("http://127.0.0.1:9222");
            let mut browser = compuse_browser::BrowserBackend::connect(endpoint, Duration::from_secs(15))
                .map_err(|error| format!("{error}. Start Chrome with --remote-debugging-port=9222 --user-data-dir=<a separate profile>"))?;
            if let Some(url) = arguments.value("url") {
                browser.navigate(url).map_err(|error| error.to_string())?;
            }
            Ok(Box::new(browser))
        }
        "windows" => focused_backend(arguments),
        "macos" => frontmost_mac_backend(arguments),
        "linux" => focused_linux_backend(arguments),
        other => Err(format!(
            "unknown backend {other}; choose windows, macos, linux, or browser"
        )),
    }
}

#[cfg(windows)]
fn focused_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let target = if arguments.value("delay").is_none()
        && let Some(app) = arguments.values("app").first()
        && let Some(win) = compuse_windows::desktop::find_window(app)
    {
        if win.is_minimized {
            let _ = compuse_windows::desktop::activate_window(win.hwnd);
        }
        eprintln!(
            "Matched open window {} (pid {}): {}",
            win.image_name,
            win.process_id,
            companion::printable(&win.title)
        );
        compuse_windows::WindowTarget::from_raw_handle(win.hwnd)
            .map_err(|error| error.to_string())?
    } else {
        let delay = arguments.number("delay")?.unwrap_or(3);
        eprintln!("Focus the target window; attaching in {delay} s.");
        std::thread::sleep(Duration::from_secs(delay));
        compuse_windows::WindowTarget::foreground().map_err(|error| error.to_string())?
    };
    eprintln!(
        "Attached to {} (pid {}).",
        target.image_name(),
        target.process_id()
    );
    Ok(Box::new(
        compuse_windows::WindowsBackend::attach(target).map_err(|error| error.to_string())?,
    ))
}

#[cfg(windows)]
fn list_windows() -> Result<(), String> {
    let windows = compuse_windows::desktop::list_windows();
    if windows.is_empty() {
        println!("No targetable desktop windows found.");
        return Ok(());
    }
    for win in windows {
        let mut flags = Vec::new();
        if win.is_foreground {
            flags.push("foreground");
        }
        if win.is_minimized {
            flags.push("minimized");
        }
        let suffix = if flags.is_empty() {
            String::new()
        } else {
            format!(" [{}]", flags.join(", "))
        };
        println!(
            "{:<24} pid {:<6} {}{}",
            win.image_name,
            win.process_id,
            companion::printable(&win.title),
            suffix
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn list_windows() -> Result<(), String> {
    let windows = compuse_linux::desktop::list_windows();
    if windows.is_empty() {
        println!("No targetable desktop windows found.");
        return Ok(());
    }
    for win in windows {
        let suffix = if win.is_foreground {
            " [foreground]"
        } else {
            ""
        };
        println!(
            "{:<24} pid {:<6} {}{}",
            win.image_name,
            win.pid,
            companion::printable(&win.title),
            suffix
        );
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn list_windows() -> Result<(), String> {
    Err("compuse windows is currently supported on Windows and Linux".to_owned())
}

#[cfg(not(windows))]
fn focused_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let _ = (arguments, Duration::ZERO);
    Err("the windows backend needs Windows; use --backend browser, or `compuse eval`".to_owned())
}

#[cfg(target_os = "macos")]
fn frontmost_mac_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let delay = arguments.number("delay")?.unwrap_or(3);
    eprintln!("Bring the target app to the front; attaching in {delay} s.");
    std::thread::sleep(Duration::from_secs(delay));
    let backend =
        compuse_macos::MacBackend::attach_frontmost().map_err(|error| error.to_string())?;
    eprintln!("Attached to {}.", backend.image_name());
    Ok(Box::new(backend))
}

#[cfg(not(target_os = "macos"))]
fn frontmost_mac_backend(_: &Arguments) -> Result<Box<dyn Backend>, String> {
    Err("the macos backend needs macOS; use --backend browser, or `compuse eval`".to_owned())
}

#[cfg(target_os = "linux")]
fn focused_linux_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let target = if arguments.value("delay").is_none()
        && let Some(app) = arguments.values("app").first()
        && let Ok(found) = compuse_linux::LinuxWindowTarget::from_query(app)
    {
        eprintln!(
            "Matched open window {} (pid {}): {}",
            found.image_name(),
            found.process_id(),
            companion::printable(found.title())
        );
        found
    } else {
        let delay = arguments.number("delay")?.unwrap_or(3);
        eprintln!("Focus the target window; attaching in {delay} s.");
        std::thread::sleep(Duration::from_secs(delay));
        compuse_linux::LinuxWindowTarget::foreground().map_err(|error| error.to_string())?
    };
    eprintln!(
        "Attached to {} (pid {}).",
        target.image_name(),
        target.process_id()
    );
    Ok(Box::new(
        compuse_linux::LinuxBackend::attach(target).map_err(|error| error.to_string())?,
    ))
}

#[cfg(not(target_os = "linux"))]
fn focused_linux_backend(_: &Arguments) -> Result<Box<dyn Backend>, String> {
    Err("the linux backend needs Linux; use --backend browser, or `compuse eval`".to_owned())
}

fn snapshot(arguments: &Arguments) -> Result<(), String> {
    let mut backend = backend(arguments)?;
    let clock = Instant::now();
    let raw = backend.snapshot().map_err(|error| error.to_string())?;
    let elapsed = clock.elapsed();
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    print!("{}", snapshot.render());
    eprintln!(
        "observe {:.1} ms, {} elements, {} dropped",
        elapsed.as_secs_f64() * 1000.0,
        snapshot.elements().len(),
        snapshot.dropped()
    );
    Ok(())
}

fn run(arguments: &Arguments) -> Result<(), String> {
    let task = arguments.positional.join(" ");
    if task.trim().is_empty() {
        return Err(
            "give the task as text, for example: compuse run --app notepad.exe \"type hello\""
                .to_owned(),
        );
    }
    let applications = arguments.values("app");
    if applications.is_empty() {
        return Err("--app is required: name every application the agent may operate, for example --app notepad.exe".to_owned());
    }
    #[cfg(windows)]
    let (target_is_fg, target_hwnd) = applications
        .first()
        .and_then(|app| compuse_windows::desktop::find_window(app))
        .map_or((None, None), |win| {
            (Some(win.is_foreground), Some(win.hwnd))
        });
    #[cfg(not(windows))]
    let (target_is_fg, _target_hwnd): (Option<bool>, Option<isize>) = (None, None);

    let mode = mode::select_mode(arguments.value("mode"), &task, target_is_fg)?;
    match mode {
        mode::ExecutionMode::Point => return vision::point(arguments),
        mode::ExecutionMode::Vision => return vision::see(arguments),
        mode::ExecutionMode::Background | mode::ExecutionMode::Foreground => {}
    }

    #[cfg(windows)]
    let panel_run =
        arguments.value("panel-run").is_some() && arguments.value("gui-confirm").is_some();
    #[cfg(windows)]
    let _ghost_guard = if mode == mode::ExecutionMode::Background && !panel_run {
        target_hwnd.map(|hwnd| {
            eprintln!("Mode: background (ghost — keeping your mouse and foreground window).");
            compuse_windows::desktop::BackgroundSession::enter(hwnd)
        })
    } else {
        None
    };

    let choice = providers::choose(arguments)?;
    let backend = backend(arguments)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    #[cfg(windows)]
    let primary_app = applications
        .first()
        .cloned()
        .unwrap_or_else(|| "desktop".to_owned());
    let mut engine = Engine::new(
        backend,
        choice.planner(),
        TerminalConfirmer {
            cancelled: Arc::clone(&cancelled),
            gui: arguments.value("gui-confirm").is_some(),
        },
        Policy::new(applications),
        limits(arguments)?,
    );
    let flag = engine.cancel_flag();
    #[cfg(windows)]
    if panel_run {
        let panel_cancel = Arc::clone(&flag);
        let confirmation_cancel = Arc::clone(&cancelled);
        std::thread::spawn(move || {
            let _ = std::io::stdin().lock().read_line(&mut String::new());
            confirmation_cancel.store(true, Ordering::SeqCst);
            panel_cancel.store(true, Ordering::SeqCst);
        });
    }
    let cancel_for_ctrlc = Arc::clone(&flag);
    let cancelled_for_ctrlc = Arc::clone(&cancelled);
    ctrlc::set_handler(move || {
        if cancel_for_ctrlc.swap(true, Ordering::SeqCst) {
            eprintln!("\nStopped.");
            std::process::exit(130);
        }
        cancelled_for_ctrlc.store(true, Ordering::SeqCst);
        eprintln!("\nCancelling after the current step; press Ctrl+C again to stop now.");
    })
    .map_err(|error| format!("could not install the Ctrl+C handler: {error}"))?;

    let run_done = Arc::new(AtomicBool::new(false));
    #[cfg(windows)]
    if mode == mode::ExecutionMode::Foreground
        && let Some(origin) = compuse_windows::desktop::cursor_position()
    {
        compuse_windows::desktop::reset_mouse_yield_origin();
        let watch_done = Arc::clone(&run_done);
        let watch_cancel = Arc::clone(&flag);
        std::thread::spawn(move || {
            while !watch_done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(120));
                if compuse_windows::desktop::mouse_moved_far(origin, 45) {
                    watch_cancel.store(true, Ordering::SeqCst);
                    eprintln!("\nYielded control: physical mouse movement detected.");
                    break;
                }
            }
        });
    }

    if let Some(book) = load_memory(arguments)? {
        engine = engine.with_memory(book);
    }
    if let Some(limit) = choice.compact_shortlist {
        engine = engine.with_compact_shortlist(limit);
    }
    if arguments.value("vision-first").is_some() {
        engine = engine.with_initial_vision(true);
    }
    if let Some(host) = companion::mcp_host(arguments)? {
        engine = engine.with_tools(Box::new(host));
    }
    let stream = arguments.value("stream").is_some();
    if let Some(context) = arguments.value("conversation-context") {
        engine = engine.with_conversation(context);
    }
    if stream {
        engine = engine.with_step_observer(|step| {
            let plan = match step.plan {
                compuse_agent::PlanTrace::Accepted(status) => format!("{status:?}").to_lowercase(),
                compuse_agent::PlanTrace::Rejected(_) => "rejected".to_owned(),
            };
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "step {}: {plan}", step.index).and_then(|()| out.flush());
        });
    }
    #[cfg(windows)]
    let _status_pill = if arguments.value("gui-confirm").is_some() {
        let label = format!("Compuse ({}): {primary_app}", mode.as_str());
        compuse_windows::pill::StatusPill::show(&label).ok()
    } else {
        None
    };

    let clock = Instant::now();
    let report = engine.run(&task);
    run_done.store(true, Ordering::SeqCst);
    save_memory(arguments, engine.take_memory().as_ref())?;
    let value = report::run_json(&choice.label, &report, clock.elapsed());
    if stream {
        println!("outcome: {}", report.result.outcome().token());
    } else {
        print!("{}", report::run_summary(&value));
    }
    write_json(arguments, &value)
}

fn main() {
    let arguments = match Arguments::parse(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("{error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let result = match arguments.command.as_str() {
        "run" => run(&arguments),
        "snapshot" => snapshot(&arguments),
        "eval" => eval(&arguments),
        "sessions" => sessions::show(&arguments),
        "hook" => sessions::hook(&arguments),
        "companion" => companion::companion(&arguments),
        "delegate" => companion::delegate(&arguments),
        "mcp" => companion::mcp(&arguments),
        "config" => config::run(&arguments),
        "routines" => routines::run(&arguments),
        "setup" => setup::run(&arguments),
        "point" => vision::point(&arguments),
        "see" => vision::see(&arguments),
        "voice" => voice::run_voice(&arguments),
        "jarvis" => jarvis::run_cli(&arguments),
        "tray" => watch::run_tray_daemon(),
        "windows" => list_windows(),
        "tasks" => {
            for task in suite() {
                println!("{:<24} {}", task.id, task.instruction);
            }
            Ok(())
        }
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command {other}\n\n{USAGE}")),
    };
    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
