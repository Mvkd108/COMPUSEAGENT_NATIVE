use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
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
    profile: Profile,
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Profile(PathBuf);

impl Profile {
    fn create() -> Self {
        static NEXT_PROFILE: AtomicU64 = AtomicU64::new(0);
        loop {
            let id = NEXT_PROFILE.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("compuse-chrome-{}-{id}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not create Chrome test profile: {error}"),
            }
        }
    }

    fn debug_port(&self) -> Option<u16> {
        std::fs::read_to_string(self.0.join("DevToolsActivePort"))
            .ok()?
            .lines()
            .next()?
            .parse()
            .ok()
            .filter(|port| *port != 0)
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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

fn launch() -> (Browser, BrowserBackend) {
    let chrome = chrome_path().expect("set COMPUSE_CHROME to a Chrome or Chromium binary");
    let profile = Profile::create();
    let log = profile.0.join("chrome.stderr");
    let child = Command::new(chrome)
        .args([
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
            "--remote-debugging-port=0",
        ])
        .arg(format!("--user-data-dir={}", profile.0.display()))
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(&log).unwrap())
        .spawn()
        .unwrap();
    let mut browser = Browser { child, profile };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(1)))
        .proxy(None)
        .build()
        .into();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut last_discovery = None;
    loop {
        if let Some(status) = browser.child.try_wait().unwrap() {
            panic!(
                "Chrome exited before CDP was ready ({status}): {}",
                chrome_stderr(&log)
            );
        }
        if let Some(port) = browser.profile.debug_port() {
            let endpoint = format!("http://127.0.0.1:{port}");
            match page_target_ready(&agent, &endpoint) {
                Ok(true) => {
                    let backend =
                        BrowserBackend::connect(&endpoint, Duration::from_secs(10)).unwrap();
                    return (browser, backend);
                }
                result => last_discovery = Some(result),
            }
        }
        assert!(
            Instant::now() < deadline,
            "Chrome did not publish a ready CDP page before the startup deadline (discovery: {last_discovery:?}): {}",
            chrome_stderr(&log)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn chrome_stderr(log: &std::path::Path) -> String {
    std::fs::read_to_string(log).unwrap_or_else(|error| error.to_string())
}

fn page_target_ready(agent: &ureq::Agent, endpoint: &str) -> Result<bool, String> {
    let body = agent
        .get(format!("{endpoint}/json/list"))
        .call()
        .map_err(|err| err.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|err| err.to_string())?;
    let targets: serde_json::Value = serde_json::from_str(&body).map_err(|err| err.to_string())?;
    Ok(targets
        .as_array()
        .into_iter()
        .flatten()
        .find(|target| target["type"] == "page")
        .and_then(|target| target["webSocketDebuggerUrl"].as_str())
        .is_some_and(|url| !url.is_empty()))
}

#[test]
fn cdp_readiness_requires_a_page_websocket_not_just_a_listener() {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .proxy(None)
        .build()
        .into();
    for (response, ready) in [
        ("[]", false),
        (r#"[{"type":"page"}]"#, false),
        (
            r#"[{"type":"page","webSocketDebuggerUrl":"ws://127.0.0.1/devtools/page/1"}]"#,
            true,
        ),
    ] {
        let port = serve(vec![("/json/list", response.to_owned())]);
        assert_eq!(
            page_target_ready(&agent, &format!("http://127.0.0.1:{port}")).unwrap(),
            ready
        );
    }
}

fn open_page(backend: &mut BrowserBackend) {
    let url = format!(
        "data:text/html,{}",
        PAGE.replace('#', "%23").replace('\n', "")
    );
    backend.navigate(&url).unwrap();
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
    let (_browser, mut backend) = launch();
    open_page(&mut backend);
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
    let (_browser, mut backend) = launch();
    open_page(&mut backend);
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
    let (_browser, mut backend) = launch();
    open_page(&mut backend);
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

fn serve(pages: Vec<(&'static str, String)>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let pages: Vec<(&'static str, String)> = pages
        .into_iter()
        .map(|(page, body)| (page, body.replace("{port}", &port.to_string())))
        .collect();
    let pages = std::sync::Arc::new(pages);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let pages = std::sync::Arc::clone(&pages);
            std::thread::spawn(move || {
                let mut stream = stream;
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buffer = [0u8; 4096];
                let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                if read == 0 {
                    return;
                }
                let request = String::from_utf8_lossy(&buffer[..read]);
                let path = request.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let response = match pages.iter().find(|(page, _)| *page == path) {
                    Some((_, body)) if body.starts_with("REDIRECT ") => {
                        format!(
                            "HTTP/1.1 302 Found\r\nlocation: {}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                            &body[9..]
                        )
                    }
                    Some((_, body)) => format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    ),
                    None => {
                        "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                            .to_owned()
                    }
                };
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
            });
        }
    });
    port
}

struct Navigator {
    url: String,
    step: usize,
}

impl Planner for Navigator {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        self.step += 1;
        let snapshot = request
            .text
            .split("observation:\nsnapshot ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap();
        let document = request
            .text
            .lines()
            .map(str::trim_start)
            .find(|line| line.split(' ').nth(1) == Some("document"))
            .and_then(|line| line.split(' ').next())
            .unwrap();
        let reply = if self.step == 1 {
            format!(
                r#"{{"snapshot":"{snapshot}","status":"continue","actions":[{{"do":"navigate","ref":"{document}","url":"{}"}}]}}"#,
                self.url
            )
        } else {
            format!(r#"{{"snapshot":"{snapshot}","status":"done","actions":[]}}"#)
        };
        Ok(PlannerReply::text(reply))
    }
}

#[test]
#[ignore = "launches a local Chrome; run with --ignored (CI sets COMPUSE_CHROME)"]
fn navigation_reaches_allowed_pages_and_redirects_off_the_allowlist_are_refused() {
    let port = serve(vec![
        ("/", "<title>Home</title><h1>Home</h1>".to_owned()),
        ("/b", "<title>Second</title><h1>Second</h1>".to_owned()),
        ("/hop", "REDIRECT http://localhost:{port}/".to_owned()),
    ]);
    let (_browser, mut backend) = launch();
    let site = format!("web:127.0.0.1:{port}");
    backend
        .navigate(&format!("http://127.0.0.1:{port}/"))
        .unwrap();
    let mut engine = Engine::new(
        backend,
        Navigator {
            url: format!("http://127.0.0.1:{port}/b"),
            step: 0,
        },
        Decline,
        Policy::new([site.clone()]),
        RunLimits::default(),
    );
    let report = engine.run("open the second page");
    assert_eq!(
        report.result.outcome(),
        OperationOutcome::Committed,
        "{:?}",
        report.steps
    );
    let (mut backend, _, _) = engine.into_parts();
    assert_eq!(backend.evaluate("location.pathname").unwrap(), "/b");

    backend
        .navigate(&format!("http://127.0.0.1:{port}/"))
        .unwrap();
    let mut engine = Engine::new(
        backend,
        Navigator {
            url: format!("http://127.0.0.1:{port}/hop"),
            step: 0,
        },
        Decline,
        Policy::new([site]),
        RunLimits::default(),
    );
    let report = engine.run("open the hop page");
    assert_eq!(
        report.result.outcome(),
        OperationOutcome::Refused,
        "{:?}",
        report.steps
    );
    assert_eq!(
        report.result.refusal().map(|refusal| refusal.code()),
        Some("application_not_allowed")
    );
}
