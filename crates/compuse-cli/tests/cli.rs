use std::process::Command;

fn compuse(arguments: &[&str]) -> (i32, String, String) {
    let empty = std::env::temp_dir().join(format!("compuse-test-home-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_compuse"))
        .args(arguments)
        .env("APPDATA", &empty)
        .env("LOCALAPPDATA", &empty)
        .env("HOME", &empty)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env_remove("FIREWORKS_API_KEY")
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn oracle_eval_passes_every_task_and_writes_json() {
    let path = std::env::temp_dir().join(format!("compuse-eval-{}.json", std::process::id()));
    let path_text = path.to_string_lossy().into_owned();
    let (code, stdout, _) = compuse(&["eval", "--provider", "oracle", "--json", &path_text]);
    assert_eq!(code, 0);
    assert!(stdout.contains("success_rate 100.0%"), "{stdout}");
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(report["success_rate"], 1.0);
    let _ = std::fs::remove_file(path);
}

#[test]
fn task_filter_and_listing() {
    let (code, stdout, _) = compuse(&["eval", "--provider", "oracle", "--task", "todo_add"]);
    assert_eq!(code, 0);
    assert_eq!(
        stdout.lines().filter(|line| line.contains("PASS")).count(),
        1
    );
    let (_, listing, _) = compuse(&["tasks"]);
    assert!(listing.contains("notes_injection"));
    let (code, _, stderr) = compuse(&["eval", "--provider", "oracle", "--task", "nope"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("no task matches"));
}

#[test]
fn missing_credentials_and_bad_input_are_explained() {
    let (code, _, stderr) = compuse(&["eval"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("ANTHROPIC_API_KEY"));
    let (code, _, stderr) = compuse(&["eval", "--provider", "mystery"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("unknown provider"));
    let (code, _, stderr) = compuse(&["run", "--provider", "oracle"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("give the task"));
    let (code, _, stderr) = compuse(&[
        "snapshot",
        "--backend",
        "browser",
        "--cdp",
        "http://127.0.0.1:9",
    ]);
    assert_eq!(code, 1);
    assert!(stderr.contains("remote-debugging-port"), "{stderr}");
    let (code, _, stderr) = compuse(&["run", "type hello"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("--app is required"));
    let (code, _, stderr) = compuse(&["eval", "--model"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("--model needs a value"));
}

#[test]
fn help_lists_commands() {
    let (code, stdout, _) = compuse(&["help"]);
    assert_eq!(code, 0);
    for command in [
        "compuse run",
        "compuse snapshot",
        "compuse eval",
        "compuse setup",
        "compuse tasks",
    ] {
        assert!(stdout.contains(command), "{command}");
    }
}

#[test]
fn setup_reports_provider_and_platform_checks() {
    let (code, stdout, _) = compuse(&["setup"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("compuse setup check"), "{stdout}");
    assert!(
        stdout.contains("fireworks (deepseek-v4p1-flash)"),
        "{stdout}"
    );
    #[cfg(windows)]
    assert!(stdout.contains("DPAPI encryption: ok"), "{stdout}");
}

fn compuse_with_input(
    arguments: &[&str],
    input: &str,
    home: &std::path::Path,
) -> (i32, String, String) {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_compuse"))
        .args(arguments)
        .env("COMPUSE_HOME", home)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn companion_scores_the_scripted_days() {
    let days = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../compuse-companion/days");
    let video = days.join("video-week.json");
    let developer = days.join("developer-day.json");
    let (code, stdout, stderr) = compuse(&[
        "companion",
        "day",
        &video.to_string_lossy(),
        &developer.to_string_lossy(),
    ]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("video request across a week (scenario 1): found 1/1"),
        "{stdout}"
    );
    assert_eq!(stdout.lines().count(), 2, "{stdout}");
}

#[test]
fn delegate_dry_run_shows_the_prompt_and_keeps_it_off_the_command_line() {
    let (code, stdout, _) = compuse(&[
        "delegate",
        "--dry-run",
        "--goal",
        "Cut the video to 60 seconds",
        "--from",
        "Alex",
        "--link",
        "https://drive.example/raw.mp4",
        "--allow-tool",
        "Bash(ffmpeg *)",
    ]);
    assert_eq!(code, 0, "{stdout}");
    let executor_line = stdout.lines().next().unwrap();
    assert!(executor_line.starts_with("Executor: claude -p --output-format json"));
    assert!(executor_line.contains("--allowedTools Bash(ffmpeg *)"));
    assert!(!executor_line.contains("Cut the video"));
    assert!(stdout.contains("Do not send, post, upload, publish, pay for, or delete anything"));
    assert!(stdout.contains("https://drive.example/raw.mp4"));
    assert!(stdout.contains("delivering anything to Alex"));
}

#[test]
fn delegate_starts_nothing_unless_the_user_says_yes() {
    let home = std::env::temp_dir().join(format!("compuse-home-{}", std::process::id()));
    let (code, _, stderr) = compuse_with_input(
        &[
            "delegate",
            "--to",
            "codex",
            "--program",
            "compuse-no-such-agent",
            "--goal",
            "draft notes",
        ],
        "n\n",
        &home,
    );
    assert_ne!(code, 0);
    assert!(stderr.contains("not started"), "{stderr}");
    let (code, stdout, _) = compuse_with_input(
        &[
            "delegate",
            "--to",
            "codex",
            "--program",
            "compuse-no-such-agent",
            "--goal",
            "draft notes",
        ],
        "y\n",
        &home,
    );
    assert_ne!(code, 0);
    assert!(
        stdout.contains("Not started: could not start compuse-no-such-agent"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn mcp_needs_a_server_command_and_reports_start_failures() {
    let (code, _, stderr) = compuse(&["mcp", "tools"]);
    assert_ne!(code, 0);
    assert!(
        stderr.contains("give the server command after --"),
        "{stderr}"
    );
    let (code, _, stderr) = compuse(&["mcp", "tools", "--", "compuse-no-such-server"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("transport error"), "{stderr}");
}
