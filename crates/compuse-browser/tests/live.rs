use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use compuse_agent::{
    Backend, ConfirmationRequest, Confirmer, Engine, ObservationBudget, Planner, PlannerError,
    PlannerReply, PlannerRequest, Policy, RunLimits, Snapshot, SnapshotId,
};
use compuse_browser::BrowserBackend;
use compuse_contracts::OperationOutcome;

const PAGE: &str = r#"<!doctype html><html><head><title>Notes</title></head><body>
<main><h1>Notes</h1>
<label>Search notes <input id="q" type="search"></label>
<button id="go" onclick="document.getElementById('out').textContent = 'Results for ' + document.getElementById('q').value">Search</button>
<label><input id="remember" type="checkbox"> Remember me</label>
<label>Password <input id="pw" type="password" value="hunter2"></label>
<p id="out">No search yet</p><div contenteditable aria-label="Rich">rich text</div></main></body></html>"#;

struct Browser {
    child: Child,
    endpoint: String,
    _profile: PathBuf,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn chrome_path() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("COMPUSE_CHROME") {
        return Some(PathBuf::from(path));
    }
    std::fs::read_dir("/opt/pw-browsers")
        .ok()?
        .filter_map(Result::ok)
        .find_map(|entry| {
            let candidate = entry.path().join("chrome-linux64/chrome");
            (entry.file_name().to_string_lossy().starts_with("chromium-") && candidate.exists())
                .then_some(candidate)
        })
}

fn launch() -> Browser {
    let chrome = chrome_path().expect("set COMPUSE_CHROME to a Chrome or Chromium binary");
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let profile =
        std::env::temp_dir().join(format!("compuse-chrome-{}-{port}", std::process::id()));
    let child = Command::new(chrome)
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
        ])
        .arg(format!("--remote-debugging-port={port}"))
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let endpoint = format!("http://127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(300));
    Browser {
        child,
        endpoint,
        _profile: profile,
    }
}

fn open_page(browser: &Browser) -> BrowserBackend {
    let mut backend = BrowserBackend::connect(&browser.endpoint, Duration::from_secs(10)).unwrap();
    let url = format!(
        "data:text/html,{}",
        PAGE.replace('#', "%23").replace('\n', "")
    );
    backend.navigate(&url).unwrap();
    backend
}

fn reference(text: &str, role: &str, name: &str) -> String {
    let quoted = serde_json::to_string(name).unwrap();
    text.lines()
        .map(str::trim_start)
        .find(|line| {
            line.split(' ').nth(1) == Some(role)
                && line
                    .splitn(3, ' ')
                    .nth(2)
                    .is_some_and(|rest| rest.starts_with(&quoted))
        })
        .and_then(|line| line.split(' ').next())
        .unwrap_or_else(|| panic!("no {role} {name:?} in\n{text}"))
        .to_owned()
}

struct ScriptedSearch {
    step: usize,
}

impl Planner for ScriptedSearch {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        self.step += 1;
        let snapshot = request
            .text
            .split("observation:\nsnapshot ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap();
        let reply = if self.step == 1 {
            let search = reference(&request.text, "edit", "Search notes");
            let button = reference(&request.text, "button", "Search");
            let remember = reference(&request.text, "checkbox", "Remember me");
            format!(
                r#"{{"snapshot":"{snapshot}","status":"continue","actions":[{{"do":"set_value","ref":"{search}","text":"rust"}},{{"do":"invoke","ref":"{button}"}},{{"do":"toggle","ref":"{remember}"}}]}}"#
            )
        } else {
            format!(r#"{{"snapshot":"{snapshot}","status":"done","actions":[]}}"#)
        };
        Ok(PlannerReply::text(reply))
    }
}

struct Decline;

impl Confirmer for Decline {
    fn confirm(&mut self, _: &ConfirmationRequest<'_>) -> bool {
        false
    }
}

#[test]
#[ignore = "launches a local Chrome; run with --ignored (CI sets COMPUSE_CHROME)"]
fn observation_reads_roles_names_states_and_hides_passwords() {
    let browser = launch();
    let mut backend = open_page(&browser);
    let raw = backend.snapshot().unwrap();
    assert_eq!(raw.application, "web:data");
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    let text = snapshot.render();
    reference(&text, "edit", "Search notes");
    reference(&text, "button", "Search");
    reference(&text, "checkbox", "Remember me");
    assert!(text.contains(" password "), "{text}");
    assert!(!text.contains("hunter2"), "{text}");
    assert!(text.contains("\"No search yet\""), "{text}");
    assert!(!text.contains('\u{2022}'), "password length leaked: {text}");
    assert!(!text.contains(" pane "), "inner editor leaked: {text}");
    let writable = text
        .lines()
        .filter(|line| line.contains("set_value"))
        .count();
    assert_eq!(writable, 3, "{text}");
    reference(&text, "edit", "Rich");
}

#[test]
#[ignore = "launches a local Chrome; run with --ignored (CI sets COMPUSE_CHROME)"]
fn engine_completes_a_task_in_a_real_browser_and_the_dom_confirms_it() {
    let browser = launch();
    let backend = open_page(&browser);
    let mut engine = Engine::new(
        backend,
        ScriptedSearch { step: 0 },
        Decline,
        Policy::new(["web:data"]),
        RunLimits::default(),
    );
    let report = engine.run("Search my notes for rust and tick remember me");
    assert_eq!(
        report.result.outcome(),
        OperationOutcome::Committed,
        "{:?}",
        report.steps
    );
    let (mut backend, _, _) = engine.into_parts();
    assert_eq!(
        backend
            .evaluate("document.getElementById('q').value")
            .unwrap(),
        "rust"
    );
    assert_eq!(
        backend
            .evaluate("document.getElementById('out').textContent")
            .unwrap(),
        "Results for rust"
    );
    assert_eq!(
        backend
            .evaluate("document.getElementById('remember').checked")
            .unwrap(),
        true
    );
    let codes: Vec<_> = report
        .result
        .evidence()
        .iter()
        .map(|item| item.code().to_owned())
        .collect();
    assert!(
        codes.contains(&"value_observed".to_owned())
            && codes.contains(&"state_observed".to_owned()),
        "{codes:?}"
    );
}

#[test]
#[ignore = "launches a local Chrome; run with --ignored (CI sets COMPUSE_CHROME)"]
fn backend_refuses_to_write_password_fields_and_keys_type_text() {
    let browser = launch();
    let mut backend = open_page(&browser);
    let raw = backend.snapshot().unwrap();
    let password = raw
        .elements
        .iter()
        .find(|element| element.is_password)
        .unwrap()
        .handle
        .clone();
    let search = raw
        .elements
        .iter()
        .find(|element| element.name == "Search notes")
        .unwrap()
        .handle
        .clone();
    let result = backend.perform(
        Some(&password),
        &compuse_agent::Command::SetValue("x".to_owned()),
    );
    assert!(result.is_err());
    assert_eq!(
        backend
            .evaluate("document.getElementById('pw').value")
            .unwrap(),
        "hunter2"
    );
    backend
        .perform(Some(&search), &compuse_agent::Command::Focus)
        .unwrap();
    for key in ["r", "u", "s", "t"] {
        backend
            .perform(
                None,
                &compuse_agent::Command::Key(compuse_agent::KeyChord::parse(key).unwrap()),
            )
            .unwrap();
    }
    assert_eq!(
        backend
            .evaluate("document.getElementById('q').value")
            .unwrap(),
        "rust"
    );
}
