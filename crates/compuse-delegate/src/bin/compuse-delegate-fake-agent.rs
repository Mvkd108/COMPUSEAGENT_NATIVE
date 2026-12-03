use std::io::Read;
use std::time::Duration;

use serde_json::json;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut prompt = String::new();
    let _ = std::io::stdin().read_to_string(&mut prompt);
    let behavior = std::fs::read_to_string("behavior").unwrap_or_default();
    let behavior = behavior.trim();
    if behavior == "hang" {
        std::thread::sleep(Duration::from_secs(30));
    }
    let _ = std::fs::write("draft.txt", format!("{} bytes of brief", prompt.len()));
    let summary = format!(
        "made draft.txt; rules seen: {}; args: {}",
        prompt.contains("Do not send"),
        arguments.join(" ")
    );
    let codex = arguments.first().is_some_and(|first| first == "exec");
    match (codex, behavior) {
        (false, "fail") => {
            println!("{}", json!({ "result": "Not logged in", "is_error": true }));
            std::process::exit(1);
        }
        (false, "garbage") => println!("not json"),
        (false, _) => println!(
            "{}",
            json!({ "result": summary, "session_id": "s-1", "total_cost_usd": 0.12, "is_error": false })
        ),
        (true, "fail") => {
            println!(
                "{}",
                json!({ "type": "thread.started", "thread_id": "t-1" })
            );
            println!(
                "{}",
                json!({ "type": "turn.failed", "error": { "message": "quota exceeded" } })
            );
            std::process::exit(1);
        }
        (true, _) => {
            println!(
                "{}",
                json!({ "type": "thread.started", "thread_id": "t-1" })
            );
            println!("{}", json!({ "type": "turn.started" }));
            println!(
                "{}",
                json!({ "type": "item.completed", "item": { "id": "i0", "type": "reasoning", "text": "thinking" } })
            );
            println!(
                "{}",
                json!({ "type": "item.completed", "item": { "id": "i1", "type": "agent_message", "text": summary } })
            );
            println!("{}", json!({ "type": "turn.completed", "usage": {} }));
        }
    }
}
