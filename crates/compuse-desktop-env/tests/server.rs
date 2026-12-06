use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use compuse_agent::{
    ConfirmationRequest, Confirmer, Engine, Planner, PlannerError, PlannerReply, PlannerRequest,
    Policy, RunLimits,
};
use compuse_contracts::OperationOutcome;
use compuse_desktop_env::{APPLICATION, DesktopEnvBackend};

const NOTES: &str = include_str!("fixtures/gtk-notes.xml");

#[derive(Default)]
struct Vm {
    executed: Vec<String>,
    searched: bool,
}

fn request(stream: &mut std::net::TcpStream) -> Option<(String, String)> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1)?.to_owned();
    let mut length = 0;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        if header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some((path, String::from_utf8(body).ok()?))
}

fn serve(vm: Arc<Mutex<Vm>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let Some((path, body)) = request(&mut stream) else {
                continue;
            };
            let reply = {
                let mut vm = vm.lock().unwrap();
                match path.as_str() {
                    "/accessibility" => {
                        let tree = if vm.searched {
                            NOTES.replace("No search yet", "Results for rust")
                        } else {
                            NOTES.to_owned()
                        };
                        serde_json::json!({ "AT": tree }).to_string()
                    }
                    "/execute" => {
                        let payload: serde_json::Value = serde_json::from_str(&body).unwrap();
                        let code = payload["command"][2].as_str().unwrap().to_owned();
                        vm.searched |= code.contains("pyautogui.click(50, 65)");
                        vm.executed.push(code);
                        serde_json::json!({"status": "success", "output": "", "error": "", "returncode": 0}).to_string()
                    }
                    _ => String::new(),
                }
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
        }
    });
    address
}

struct ClickSearch {
    calls: usize,
}

impl Planner for ClickSearch {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        self.calls += 1;
        let observation = request.text.split("observation:\n").nth(1).unwrap_or("");
        let snapshot = observation.split(' ').nth(1).unwrap_or("s0");
        if observation.contains("Results for rust") {
            return Ok(PlannerReply::text(format!(
                r#"{{"snapshot":"{snapshot}","status":"done","actions":[]}}"#
            )));
        }
        let button = observation
            .lines()
            .map(str::trim_start)
            .find(|line| line.contains(r#" button "Search""#))
            .and_then(|line| line.split(' ').next())
            .unwrap_or("e0");
        Ok(PlannerReply::text(format!(
            r#"{{"snapshot":"{snapshot}","status":"continue","actions":[{{"do":"invoke","ref":"{button}"}}]}}"#
        )))
    }
}

struct Deny;

impl Confirmer for Deny {
    fn confirm(&mut self, _: &ConfirmationRequest<'_>) -> bool {
        false
    }
}

#[test]
fn the_engine_drives_an_osworld_style_vm_server() {
    let vm = Arc::new(Mutex::new(Vm::default()));
    let server = serve(Arc::clone(&vm));
    let backend = DesktopEnvBackend::new(&server, Duration::from_secs(10));
    let mut engine = Engine::new(
        Box::new(backend),
        Box::new(ClickSearch { calls: 0 }),
        Deny,
        Policy::new([APPLICATION]),
        RunLimits::default(),
    );
    let report = engine.run("search my notes");
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    let vm = vm.lock().unwrap();
    assert_eq!(vm.executed.len(), 1, "{:?}", vm.executed);
    assert!(vm.executed[0].starts_with("import pyautogui"));
    assert!(vm.executed[0].contains("pyautogui.click(50, 65)"));
}
