use std::process::Command;

fn compuse(arguments: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_compuse"))
        .args(arguments)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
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
        "compuse tasks",
    ] {
        assert!(stdout.contains(command), "{command}");
    }
}
