use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use compuse_companion::{Artifact, AttentionPolicy, Brief, DayScript, run_day};
use compuse_delegate::{
    ClaudeCode, Codex, Executor, Fetcher, Job, JobStatus, links_to_fetch, prepare,
};
use compuse_mcp::{Client, Gate, Implementation, McpToolHost, Stdio, Tool, ToolPolicy, Verdict};

use crate::args::Arguments;
use crate::sessions::{data_directory, now_ms};

pub fn printable(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() && c != '\n' && c != '\t' {
                '?'
            } else {
                c
            }
        })
        .collect()
}

pub(crate) fn ask(question: &str) -> bool {
    eprint!("{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer).is_ok()
        && matches!(answer.trim(), "y" | "Y" | "yes" | "Yes")
}

pub fn companion(arguments: &Arguments) -> Result<(), String> {
    match arguments.positional.first().map(String::as_str) {
        Some("day") => days(&arguments.positional[1..]),
        Some("watch") => crate::watch::watch(arguments),
        _ => Err("usage: compuse companion day FILE... | compuse companion watch".to_owned()),
    }
}

fn days(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Err("give at least one day script".to_owned());
    }
    let policy = AttentionPolicy::default();
    let mut late = 0;
    for path in paths {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
        let script: DayScript =
            serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))?;
        let score = run_day(&script, policy)?;
        println!(
            "{}: found {}/{}, useful surfacings {}/{}, interrupts {} (max {} in an hour, {} for one item), closures {}/{}",
            score.name,
            score.found,
            score.expected,
            score.useful_surfacings,
            score.surfacings,
            score.interrupts,
            score.max_interrupts_in_an_hour,
            score.max_interrupts_for_one_item,
            score.closures_correct,
            score.closures_checked
        );
        for line in score
            .missed
            .iter()
            .map(|text| format!("missed {text}"))
            .chain(
                score
                    .unexpected
                    .iter()
                    .map(|text| format!("unexpected {text}")),
            )
            .chain(score.unwanted.iter().map(|text| format!("unwanted {text}")))
            .chain(score.late.iter().map(|text| format!("late {text}")))
            .chain(
                score
                    .wrong_closures
                    .iter()
                    .map(|text| format!("wrong closure {text}")),
            )
        {
            println!("  {line}");
        }
        late += score.missed.len() + score.late.len() + score.wrong_closures.len();
    }
    if late == 0 {
        Ok(())
    } else {
        Err(format!("{late} expectation(s) not met"))
    }
}

fn brief(arguments: &Arguments) -> Result<Brief, String> {
    let goal = arguments
        .value("goal")
        .or_else(|| arguments.positional.first().map(String::as_str))
        .ok_or("give the task with --goal \"...\"")?
        .to_owned();
    let requested_by = arguments.value("from").map(str::to_owned);
    let mut artifacts: Vec<Artifact> = arguments
        .values("file")
        .into_iter()
        .map(Artifact::File)
        .collect();
    artifacts.extend(arguments.values("link").into_iter().map(Artifact::Link));
    let confirm_before = vec![match &requested_by {
        Some(name) => format!("delivering anything to {name}"),
        None => "sending anything to anyone".to_owned(),
    }];
    Ok(Brief {
        goal: goal.clone(),
        requested_by,
        due_ms: None,
        context: arguments.values("context"),
        artifacts,
        acceptance: arguments.value("done-when").unwrap_or(&goal).to_owned(),
        confirm_before,
    })
}

fn job_folder(arguments: &Arguments) -> Result<PathBuf, String> {
    let folder = match arguments.value("folder") {
        Some(folder) => PathBuf::from(folder),
        None => data_directory()
            .ok_or("no data directory; pass --folder")?
            .join("jobs")
            .join(now_ms().to_string()),
    };
    compuse_switchboard::create_private_directory(&folder)
        .map_err(|error| format!("could not create {}: {error}", folder.display()))?;
    Ok(folder)
}

struct BrowserFetcher(compuse_browser::BrowserBackend);

const FETCH_TIMEOUT: Duration = Duration::from_secs(30 * 60);

impl Fetcher for BrowserFetcher {
    fn fetch(&mut self, url: &str, folder: &Path) -> Result<PathBuf, String> {
        self.0
            .download(url, folder, FETCH_TIMEOUT)
            .map_err(|error| error.to_string())
    }
}

fn fetch_inputs(
    arguments: &Arguments,
    brief: compuse_companion::Brief,
    folder: &Path,
    dry_run: bool,
) -> Result<compuse_companion::Brief, String> {
    let Some(endpoint) = arguments.value("fetch-with") else {
        return Ok(brief);
    };
    let links = links_to_fetch(&brief);
    if links.is_empty() {
        return Ok(brief);
    }
    println!("Prepare: download into the job folder with your signed-in browser:");
    for (_, site) in &links {
        println!("- a link on {}", site.trim_start_matches("web:"));
    }
    if dry_run {
        return Ok(brief);
    }
    if !ask("Download these with your browser? Your cookies for those sites are used.") {
        return Err("not started".to_owned());
    }
    let backend = compuse_browser::BrowserBackend::connect(endpoint, Duration::from_secs(15))
        .map_err(|error| error.to_string())?;
    prepare(&brief, folder, &mut BrowserFetcher(backend)).map_err(|error| error.to_string())
}

pub fn delegate(arguments: &Arguments) -> Result<(), String> {
    let brief = brief(arguments)?;
    let executor: Box<dyn Executor> = match arguments.value("to").unwrap_or("claude") {
        "claude" => {
            let mut claude = ClaudeCode {
                allowed_tools: arguments.values("allow-tool"),
                model: arguments.value("model").map(str::to_owned),
                ..ClaudeCode::default()
            };
            if let Some(budget) = arguments.value("budget") {
                claude.max_budget_usd = Some(
                    budget
                        .parse()
                        .map_err(|_| "--budget must be a number of dollars")?,
                );
            }
            if let Some(program) = arguments.value("program") {
                claude.program = PathBuf::from(program);
            }
            Box::new(claude)
        }
        "codex" => {
            let mut codex = Codex {
                model: arguments.value("model").map(str::to_owned),
                ..Codex::default()
            };
            if let Some(program) = arguments.value("program") {
                codex.program = PathBuf::from(program);
            }
            Box::new(codex)
        }
        other => return Err(format!("unknown executor {other}; use claude or codex")),
    };
    let minutes = arguments.number("timeout-minutes")?.unwrap_or(30);
    let dry_run = arguments.value("dry-run").is_some();
    let folder = if dry_run {
        PathBuf::from(arguments.value("folder").unwrap_or("<new job folder>"))
    } else {
        job_folder(arguments)?
    };
    let brief = fetch_inputs(arguments, brief, &folder, dry_run)?;
    let job = Job::from_brief(&brief, folder, Duration::from_secs(minutes * 60));
    println!(
        "Executor: {} {}\nJob folder: {}\nPrompt (sent on stdin):\n{}",
        executor.program().display(),
        executor.arguments().join(" "),
        job.workspace.display(),
        job.prompt
    );
    if dry_run {
        return Ok(());
    }
    if !ask(&format!(
        "Start {} on this job? It runs on this computer and may spend money.",
        executor.name()
    )) {
        return Err("not started".to_owned());
    }
    let report = executor.run(&job);
    match &report.status {
        JobStatus::Drafted => println!("Draft ready in {}", report.workspace.display()),
        JobStatus::Failed(reason) => println!("Failed: {}", printable(reason)),
        JobStatus::TimedOut => println!("Stopped after {minutes} minutes"),
        JobStatus::NotStarted(reason) => println!("Not started: {}", printable(reason)),
    }
    if let Some(summary) = report.quoted_summary() {
        println!("{}", printable(&summary));
    }
    if let Some(session) = &report.session {
        println!("Session: {}", printable(session));
    }
    if let Some(cost) = report.cost_usd {
        println!("Cost: ${cost:.2}");
    }
    if report.status == JobStatus::Drafted {
        Ok(())
    } else {
        Err("the job did not produce a draft".to_owned())
    }
}

fn server_command(arguments: &Arguments, skip: usize) -> Result<(String, Command), String> {
    let command_line = arguments
        .positional
        .get(skip..)
        .filter(|rest| !rest.is_empty())
        .ok_or("give the server command after --, for example: -- npx some-mcp-server")?;
    let name = Path::new(&command_line[0]).file_stem().map_or_else(
        || command_line[0].clone(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let mut command = Command::new(&command_line[0]);
    command.args(&command_line[1..]);
    Ok((name, command))
}

fn policy(arguments: &Arguments, server: &str) -> ToolPolicy {
    let mut policy = ToolPolicy::default();
    if arguments.value("trust").is_some() {
        policy.trust_server(server);
    }
    for tool in arguments.values("read-only") {
        policy.mark_read_only(server, &tool);
    }
    for tool in arguments.values("deny") {
        policy.deny(server, &tool);
    }
    policy
}

fn connect(arguments: &Arguments, skip: usize) -> Result<(String, Client<Stdio>), String> {
    let (server, mut command) = server_command(arguments, skip)?;
    let transport = Stdio::spawn(&mut command).map_err(|error| error.to_string())?;
    let client = Client::connect(
        transport,
        &server,
        Implementation {
            name: "compuse".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        Duration::from_secs(arguments.number("timeout-seconds")?.unwrap_or(30)),
    )
    .map_err(|error| error.to_string())?;
    Ok((server, client))
}

pub fn mcp(arguments: &Arguments) -> Result<(), String> {
    match arguments.positional.first().map(String::as_str) {
        Some("tools") => mcp_tools(arguments),
        Some("call") => mcp_call(arguments),
        _ => Err("usage: compuse mcp tools|call [options] -- SERVER COMMAND".to_owned()),
    }
}

fn mcp_tools(arguments: &Arguments) -> Result<(), String> {
    let (server, mut client) = connect(arguments, 1)?;
    let policy = policy(arguments, &server);
    let tools = client.list_tools().map_err(|error| error.to_string())?;
    println!(
        "{} tool(s) from {} ({:?})",
        tools.len(),
        printable(&server),
        client.negotiated()
    );
    for tool in &tools {
        let risk = policy.risk(tool);
        let description: String = tool
            .description
            .as_deref()
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(100)
            .collect();
        println!(
            "  {}  [{:?}{}]  {}",
            printable(&tool.name),
            risk.level,
            if risk.open_world { ", open world" } else { "" },
            printable(&description)
        );
    }
    Ok(())
}

fn mcp_call(arguments: &Arguments) -> Result<(), String> {
    let name = arguments
        .value("tool")
        .ok_or("give --tool NAME")?
        .to_owned();
    let call_arguments: serde_json::Value = match arguments.value("args") {
        Some(text) => {
            serde_json::from_str(text).map_err(|error| format!("--args is not JSON: {error}"))?
        }
        None => serde_json::json!({}),
    };
    let (server, mut client) = connect(arguments, 1)?;
    let policy = policy(arguments, &server);
    let tools = client.list_tools().map_err(|error| error.to_string())?;
    let tool: &Tool = tools
        .iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| format!("{} has no tool {name}", printable(&server)))?;
    let approved = match Gate::new(&policy).check(tool, call_arguments) {
        Verdict::Allowed(approved) => approved,
        Verdict::Refused(reason) => return Err(format!("refused: {}", printable(&reason))),
        Verdict::NeedsConfirmation(pending) => {
            eprintln!(
                "{} on {} needs your confirmation: {}\nArguments: {}",
                printable(pending.tool()),
                printable(&server),
                printable(&pending.reason),
                printable(&pending.arguments().to_string())
            );
            if !ask("Run it?") {
                return Err("not run".to_owned());
            }
            pending.confirmed_by_user()
        }
    };
    let outcome = client
        .call_tool(&approved)
        .map_err(|error| error.to_string())?;
    print!("{}", printable(&outcome.quoted()));
    if outcome.input_required {
        println!("The server asked for more input; that is not supported yet.");
    }
    if outcome.is_error {
        Err("the tool reported an error".to_owned())
    } else {
        Ok(())
    }
}

pub fn mcp_host(arguments: &Arguments) -> Result<Option<McpToolHost<Stdio>>, String> {
    let servers = arguments.values("mcp");
    if servers.is_empty() {
        return Ok(None);
    }
    let mut clients = Vec::new();
    let mut policy = ToolPolicy::default();
    for server in &servers {
        let parts: Vec<&str> = server.split_whitespace().collect();
        let Some((program, rest)) = parts.split_first() else {
            return Err("--mcp needs a command".to_owned());
        };
        let name = Path::new(program).file_stem().map_or_else(
            || (*program).to_owned(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let transport = Stdio::spawn(Command::new(program).args(rest))
            .map_err(|error| format!("{name}: {error}"))?;
        let client = Client::connect(
            transport,
            &name,
            Implementation {
                name: "compuse".to_owned(),
                version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            Duration::from_secs(30),
        )
        .map_err(|error| format!("{name}: {error}"))?;
        clients.push(client);
    }
    for server in arguments.values("trust-mcp") {
        policy.trust_server(&server);
    }
    for qualified in arguments.values("read-only-tool") {
        let (server, tool) = qualified
            .split_once('.')
            .ok_or_else(|| format!("--read-only-tool {qualified} must be SERVER.TOOL"))?;
        policy.mark_read_only(server, tool);
    }
    McpToolHost::new(clients, policy)
        .map(Some)
        .map_err(|error| error.to_string())
}
