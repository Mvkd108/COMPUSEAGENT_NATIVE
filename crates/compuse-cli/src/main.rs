mod args;
mod companion;
mod providers;
mod report;
mod sessions;
mod watch;

use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use args::Arguments;
use compuse_agent::{
    Backend, ConfirmationRequest, Confirmer, Engine, EscalatingPlanner, Goal, ObservationBudget,
    Planner, Policy, ReceiptLog, RecipeBook, RunLimits, SelectionBudget, Snapshot, SnapshotId,
};
use compuse_eval::{
    FaultyOraclePlanner, OraclePlanner, SuiteOptions, SuiteReport, Task, run_suite_with_options,
    suite,
};

const USAGE: &str = "compuse: computer-use agent

USAGE:
  compuse run --app <name> [--app ...] [backend options] [provider options] [--max-steps N] [--memory FILE] [--receipts FILE] [--goal JSON] [--json FILE] \"task\"
      Run a task. Apps are named by executable (notepad.exe, textedit); web pages by host (web:example.com).
      --goal JSON ends the run as soon as that end state is observed after an action, e.g.
        '{\"exists\":{\"role\":\"text\",\"name\":{\"contains\":\"Saved\"}}}'
      --receipts FILE appends a hash-chained receipt per action (digests only, no text) and shows
        your past decisions for the same action when asking for confirmation.
  compuse receipts FILE
      Check that a receipt file's chain is intact and count its receipts.
  compuse snapshot [backend options]
      Print what the model would see.
  compuse eval [provider options] [--task ID ...] [--passes N] [--memory FILE] [--no-goals] [--json FILE]
      Score a planner on the simulated task suite. --provider oracle runs the reference solution.
      --passes repeats the suite with one shared memory to measure replay.
      --no-goals ignores the tasks' observable end states, so runs end only when the model says done.
      --observe-changes keeps one conversation per task and, after the first step, sends only the
        elements that changed (refs stay stable; up to 8 turns, then a full observation again).
      --select-elements shows the model only the elements most related to the task on large screens
        (60 of 80 or more) and lets it ask to see the rest.

MCP TOOLS (compuse run):
  --mcp \"COMMAND ARGS\"     give the agent the tools of a stdio MCP server (repeatable; split on spaces)
  --trust-mcp NAME          use that server's own risk hints (NAME is the command's file name)
  --read-only-tool S.T      run tool T of server S without asking; every other tool asks first

MEMORY:
  --memory FILE   remember each committed task as a recipe in FILE and replay it next time
                  without calling the model. Recipes contain the task and typed text; the
                  file stays on this machine and is written readable by you only.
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
  compuse companion watch [--minutes N] [--delay S] [--utc-offset MINUTES]
      Watch the window you focus (Windows) or the app you bring to the front (macOS),
      after you agree, and print what needs you: requests, promises, questions, deadlines.
      Nothing is written to disk; password fields are never read.
      With --outbox-tool NAME [--outbox-title FIELD] [--outbox-body FIELD] [--trust]
      -- <MCP server command>, each new batch of nudges is also written through that
      tool, for example as a draft to yourself. Tools that may reach other people or
      delete data ask first.
  compuse delegate [--to claude|codex] --goal \"...\" [--from NAME] [--file F] [--link URL]
                   [--context TEXT] [--folder DIR] [--allow-tool T] [--budget USD] [--model M]
                   [--timeout-minutes N] [--dry-run]
      Hand a task to your own Claude Code or Codex, headless, in a private job folder.
      It drafts only: anything that would need permission is denied. Asks before starting.
  compuse mcp tools [--trust] -- SERVER COMMAND...
      List an MCP server's tools and the risk compuse assigns each.
  compuse mcp call --tool NAME [--args JSON] [--trust] [--read-only TOOL] [--deny TOOL] -- SERVER COMMAND...
      Call one tool. Anything but a read-only tool asks for confirmation first.

BACKEND OPTIONS:
  --backend windows|macos|browser   (default: the current desktop; browser on Linux)
  windows, macos: --delay S   attach to the window or app in front after S seconds (default 3)
  browser: --cdp URL          Chrome DevTools endpoint (default http://127.0.0.1:9222)
           --url URL          navigate the first page there before starting

PROVIDER OPTIONS:
  --provider anthropic|openai|deepseek|ollama|vllm|oracle   (default anthropic)
  --model NAME   --effort low|medium|high|xhigh|max   --base-url URL
  --escalate-to PROVIDER [--escalate-model NAME]   run every step on the provider above and hand a
      step to this stronger one when a local check fails (a rejected plan, give up, done before the
      goal is observed, or a batch with no observed effect)
  eval only: --provider faulty-oracle [--fault-every N] answers wrongly on 1 call in N, to measure
      escalation without spending money
  Credentials: ANTHROPIC_API_KEY or ANTHROPIC_AUTH_TOKEN, OPENAI_API_KEY, DEEPSEEK_API_KEY, VLLM_API_KEY.
";

struct TerminalConfirmer {
    cancelled: Arc<AtomicBool>,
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
        let record = request.track_record;
        let history = if record == compuse_agent::TrackRecord::default() {
            String::new()
        } else {
            format!(
                "\n  Before: you approved this {} time(s), {} with the effect observed; declined {}, failed {}.",
                record.approved, record.verified, record.declined, record.failed
            )
        };
        eprint!(
            "\nConfirm {} action in {}: {}{}{}?{} [y/N] ",
            request.risk.as_str(),
            request.application,
            request.command.kind(),
            companion::printable(&target),
            detail,
            history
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
        .map(|task| Task {
            goal: task.goal.filter(|_| arguments.value("no-goals").is_none()),
            ..task
        })
        .collect();
    if tasks.is_empty() {
        return Err("no task matches --task; run `compuse tasks`".to_owned());
    }
    let limits = limits(arguments)?;
    let passes = arguments.number("passes")?.unwrap_or(1).max(1);
    let options = SuiteOptions {
        observe_changes: arguments.value("observe-changes").is_some(),
        select_elements: arguments
            .value("select-elements")
            .is_some()
            .then(SelectionBudget::default),
    };
    let mut memory = load_memory(arguments)?;
    let mut reports = Vec::new();
    for _ in 0..passes {
        let mut book = memory.take().unwrap_or_default();
        let (label, mut factory) = eval_planners(arguments)?;
        let report = run_suite_with_options(
            &label,
            &tasks,
            &mut |task: &Task| factory(task),
            limits,
            Some(&mut book),
            options,
        );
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

fn receipts(arguments: &Arguments) -> Result<(), String> {
    let path = arguments
        .positional
        .first()
        .ok_or("usage: compuse receipts FILE")?;
    let log =
        ReceiptLog::load(std::path::Path::new(path)).map_err(|error| format!("{path}: {error}"))?;
    println!(
        "{} receipt(s), chain intact, head {}",
        log.receipts().len(),
        log.head()
    );
    Ok(())
}

fn load_memory(arguments: &Arguments) -> Result<Option<RecipeBook>, String> {
    arguments
        .value("memory")
        .map(|path| {
            RecipeBook::load(std::path::Path::new(path))
                .map_err(|error| format!("could not read memory {path}: {error}"))
        })
        .transpose()
}

fn save_memory(arguments: &Arguments, memory: Option<&RecipeBook>) -> Result<(), String> {
    match (arguments.value("memory"), memory) {
        (Some(path), Some(book)) => book
            .save(std::path::Path::new(path))
            .map_err(|error| format!("could not write memory {path}: {error}")),
        _ => Ok(()),
    }
}

type TaskPlanners = Box<dyn FnMut(&Task) -> Box<dyn Planner>>;

fn eval_planners(arguments: &Arguments) -> Result<(String, TaskPlanners), String> {
    let escalate_to = arguments.value("escalate-to");
    match arguments.value("provider") {
        Some("oracle") => Ok((
            "oracle".to_owned(),
            Box::new(|task: &Task| Box::new(OraclePlanner::new(task.id)) as Box<dyn Planner>),
        )),
        Some("faulty-oracle") => {
            let every = arguments.number("fault-every")?.unwrap_or(2).max(1) as usize;
            match escalate_to {
                None => Ok((
                    format!("faulty-oracle (1 in {every} calls wrong)"),
                    Box::new(move |task: &Task| {
                        Box::new(FaultyOraclePlanner::new(task.id, every)) as Box<dyn Planner>
                    }),
                )),
                Some("oracle") => Ok((
                    format!("faulty-oracle (1 in {every} calls wrong) escalating to oracle"),
                    Box::new(move |task: &Task| {
                        Box::new(EscalatingPlanner::new(
                            FaultyOraclePlanner::new(task.id, every),
                            OraclePlanner::new(task.id),
                        )) as Box<dyn Planner>
                    }),
                )),
                Some(_) => Err("--provider faulty-oracle can only escalate to oracle".to_owned()),
            }
        }
        _ => {
            let choice = providers::choose(arguments)?;
            Ok((
                choice.label.clone(),
                Box::new(move |_: &Task| choice.planner()),
            ))
        }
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
    if let Some(share) = report.frontier_call_share {
        println!("frontier calls {:.1}% of planner calls", share * 100.0);
    }
    println!(
        "success_rate {:.1}%  mean planner calls {:.2}  bytes per call {} (new {})  memory steps {}  tokens in {} out {}  wall {:.0} ms",
        report.success_rate * 100.0,
        report.mean_planner_calls,
        report.mean_request_bytes_per_call,
        report.mean_fresh_bytes_per_call,
        report.total_memory_steps,
        report.total_input_tokens,
        report.total_output_tokens,
        report.total_wall_ms
    );
}

fn backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    match arguments
        .value("backend")
        .unwrap_or(if cfg!(windows) { "windows" } else { "browser" })
    {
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
        "atspi" => atspi_backend(arguments),
        other => Err(format!(
            "unknown backend {other}; choose windows, macos, atspi, or browser"
        )),
    }
}

#[cfg(windows)]
fn focused_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let delay = arguments.number("delay")?.unwrap_or(3);
    eprintln!("Focus the target window; attaching in {delay} s.");
    std::thread::sleep(Duration::from_secs(delay));
    let target = compuse_windows::WindowTarget::foreground().map_err(|error| error.to_string())?;
    eprintln!(
        "Attached to {} (pid {}).",
        target.image_name(),
        target.process_id()
    );
    Ok(Box::new(
        compuse_windows::WindowsBackend::attach(target).map_err(|error| error.to_string())?,
    ))
}

#[cfg(not(windows))]
fn focused_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let _ = (arguments, Duration::ZERO);
    Err("the windows backend needs Windows; use --backend browser, or `compuse eval`".to_owned())
}

#[cfg(target_os = "linux")]
fn atspi_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let Some(application) = arguments.value("app") else {
        let names = compuse_atspi::applications().map_err(|error| error.to_string())?;
        return Err(format!(
            "give --app NAME; accessible applications: {}",
            names.join(", ")
        ));
    };
    let backend =
        compuse_atspi::AtspiBackend::attach(application).map_err(|error| error.to_string())?;
    Ok(Box::new(backend))
}

#[cfg(not(target_os = "linux"))]
fn atspi_backend(arguments: &Arguments) -> Result<Box<dyn Backend>, String> {
    let _ = arguments;
    Err("the atspi backend needs Linux".to_owned())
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
    let choice = providers::choose(arguments)?;
    let backend = backend(arguments)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let mut engine = Engine::new(
        backend,
        choice.planner(),
        TerminalConfirmer {
            cancelled: Arc::clone(&cancelled),
        },
        Policy::new(applications),
        limits(arguments)?,
    );
    let flag = engine.cancel_flag();
    ctrlc::set_handler(move || {
        if flag.swap(true, Ordering::SeqCst) {
            eprintln!("\nStopped.");
            std::process::exit(130);
        }
        cancelled.store(true, Ordering::SeqCst);
        eprintln!("\nCancelling after the current step; press Ctrl+C again to stop now.");
    })
    .map_err(|error| format!("could not install the Ctrl+C handler: {error}"))?;
    if let Some(book) = load_memory(arguments)? {
        engine = engine.with_memory(book);
    }
    if let Some(host) = companion::mcp_host(arguments)? {
        engine = engine.with_tools(Box::new(host));
    }
    let receipts_path = arguments.value("receipts");
    if let Some(path) = receipts_path {
        let log = ReceiptLog::load(std::path::Path::new(path))
            .map_err(|error| format!("could not read receipts {path}: {error}"))?;
        engine = engine.with_receipts(log);
    }
    let goal = arguments
        .value("goal")
        .map(|text| {
            Goal::parse(text).map_err(|error| format!("--goal is not a valid goal: {error:?}"))
        })
        .transpose()?;
    let clock = Instant::now();
    let report = match &goal {
        Some(goal) => engine.run_toward(&task, goal),
        None => engine.run(&task),
    };
    save_memory(arguments, engine.take_memory().as_ref())?;
    if let (Some(path), Some(log)) = (receipts_path, engine.take_receipts()) {
        log.save(std::path::Path::new(path))
            .map_err(|error| format!("could not write receipts {path}: {error}"))?;
    }
    let value = report::run_json(&choice.label, &report, clock.elapsed());
    print!("{}", report::run_summary(&value));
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
        "receipts" => receipts(&arguments),
        "sessions" => sessions::show(&arguments),
        "hook" => sessions::hook(&arguments),
        "companion" => companion::companion(&arguments),
        "delegate" => companion::delegate(&arguments),
        "mcp" => companion::mcp(&arguments),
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
