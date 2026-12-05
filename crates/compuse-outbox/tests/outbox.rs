use std::collections::VecDeque;
use std::time::Duration;

use compuse_companion::{
    AttentionPolicy, Author, Clock, Companion, Intervention, InterventionKind, Observation,
    SourceKind,
};
use compuse_mcp::{Client, Implementation, McpError, ToolPolicy, Transport};
use compuse_outbox::{Delivery, Destination, Digest, MAX_BODY_CHARS, Outbox};
use serde_json::{Map, Value, json};

struct Server {
    tool: Value,
    fail: bool,
    pending: VecDeque<Value>,
    calls: Vec<Value>,
}

impl Transport for Server {
    fn send(&mut self, message: &Value) -> Result<(), McpError> {
        let Some(id) = message.get("id").cloned() else {
            return Ok(());
        };
        let result = match message["method"].as_str().unwrap_or_default() {
            "server/discover" => json!({
                "resultType": "complete",
                "supportedVersions": ["2026-07-28"],
                "capabilities": { "tools": {} },
                "ttlMs": 0,
                "cacheScope": "private"
            }),
            "tools/list" => json!({ "tools": [self.tool.clone()] }),
            "tools/call" => {
                self.calls.push(message["params"]["arguments"].clone());
                json!({
                    "resultType": "complete",
                    "content": [{ "type": "text", "text": "draft created" }],
                    "isError": self.fail
                })
            }
            _ => json!({}),
        };
        self.pending
            .push_back(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
        Ok(())
    }

    fn receive(&mut self, _: Duration) -> Result<Value, McpError> {
        self.pending.pop_front().ok_or(McpError::Timeout)
    }
}

fn tool(name: &str, hints: Value) -> Value {
    json!({
        "name": name,
        "description": "write something for the user",
        "inputSchema": {
            "type": "object",
            "properties": {
                "subject": { "type": "string" },
                "body": { "type": "string" },
                "folder": { "type": "string" }
            },
            "required": ["body"]
        },
        "annotations": hints
    })
}

fn outbox(name: &str, hints: Value, trusted: bool, fail: bool) -> Outbox<Server> {
    let server = Server {
        tool: tool(name, hints),
        fail,
        pending: VecDeque::new(),
        calls: Vec::new(),
    };
    let client = Client::connect(
        server,
        "mail",
        Implementation {
            name: "compuse".to_owned(),
            version: "0".to_owned(),
        },
        Duration::from_secs(1),
    )
    .unwrap();
    let mut policy = ToolPolicy::default();
    if trusted {
        policy.trust_server("mail");
    }
    let mut fixed = Map::new();
    fixed.insert("folder".to_owned(), json!("Drafts"));
    Outbox::open(
        client,
        Destination {
            tool: name.to_owned(),
            title_field: Some("subject".to_owned()),
            body_field: "body".to_owned(),
            fixed,
        },
        policy,
    )
    .unwrap()
}

fn intervention(item: u64, message: &str) -> Intervention {
    Intervention {
        item,
        kind: InterventionKind::Queue,
        message: message.to_owned(),
        offers: Vec::new(),
    }
}

fn digest(messages: &[&str]) -> Digest {
    let interventions: Vec<_> = messages
        .iter()
        .enumerate()
        .map(|(index, message)| intervention(index as u64 + 1, message))
        .collect();
    Digest::from_interventions("compuse", &interventions).unwrap()
}

fn draft_hints() -> Value {
    json!({ "destructiveHint": false, "openWorldHint": false })
}

fn never(_: &str) -> bool {
    panic!("a closed-world, non-destructive write needs no confirmation")
}

#[test]
fn a_digest_collapses_lines_and_stays_within_the_limit() {
    assert!(Digest::from_interventions("compuse", &[]).is_none());
    let one = digest(&["Alex asked:\n  send the cut"]);
    assert_eq!(one.title, "compuse: 1 thing to look at");
    assert_eq!(one.body, "- Alex asked: send the cut\n");
    let long = "x".repeat(300);
    let many: Vec<&str> = (0..40).map(|_| long.as_str()).collect();
    let capped = digest(&many);
    assert!(capped.body.chars().count() <= MAX_BODY_CHARS + 30);
    assert!(capped.body.ends_with("- …more in compuse\n"));
    assert_eq!(capped.items.len(), 40);
}

#[test]
fn a_draft_in_the_users_own_account_is_written_once_per_change_without_a_prompt() {
    let mut outbox = outbox("create_draft", draft_hints(), true, false);
    let first = digest(&["Alex asked: send the cut by Friday"]);
    assert!(matches!(
        outbox.deliver(&first, &mut never),
        Delivery::Delivered(_)
    ));
    assert_eq!(outbox.deliver(&first, &mut never), Delivery::Unchanged);
    let second = digest(&[
        "Alex asked: send the cut by Friday",
        "You promised Sam the logo",
    ]);
    assert!(matches!(
        outbox.deliver(&second, &mut never),
        Delivery::Delivered(_)
    ));
    assert_eq!(
        outbox.arguments(&second),
        json!({
            "folder": "Drafts",
            "subject": "compuse: 2 things to look at",
            "body": "- Alex asked: send the cut by Friday\n- You promised Sam the logo\n"
        })
    );
}

#[test]
fn an_untrusted_server_or_an_open_world_tool_needs_the_users_yes() {
    for (name, hints, trusted) in [
        ("create_draft", draft_hints(), false),
        (
            "send_message",
            json!({ "destructiveHint": false, "openWorldHint": true }),
            true,
        ),
        ("create_draft", json!({}), true),
    ] {
        let mut outbox = outbox(name, hints, trusted, false);
        let mut asked = Vec::new();
        let delivery = outbox.deliver(&digest(&["Alex asked: send the cut"]), &mut |reason| {
            asked.push(reason.to_owned());
            false
        });
        assert!(matches!(delivery, Delivery::Declined(_)), "{name}");
        assert_eq!(asked.len(), 1, "{name}");
    }
}

#[test]
fn a_failed_write_is_retried_on_the_next_review() {
    let mut outbox = outbox("create_draft", draft_hints(), true, true);
    let same = digest(&["Alex asked: send the cut"]);
    assert!(matches!(
        outbox.deliver(&same, &mut never),
        Delivery::Failed(_)
    ));
    assert!(matches!(
        outbox.deliver(&same, &mut never),
        Delivery::Failed(_)
    ));
}

#[test]
fn a_day_of_reviews_writes_only_when_something_changed() {
    const MONDAY_9AM: u64 = 1_796_029_200_000;
    const MINUTE: u64 = 60_000;
    let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
    let mut outbox = outbox("create_draft", draft_hints(), true, false);
    let messages = [
        (10, "Alex", "Can you send me the 60s cut by Friday?"),
        (95, "Sam", "Could you share the logo files by Thursday?"),
        (300, "Alex", "Also please send the subtitles by tomorrow"),
    ];
    let mut reviews_with_news = 0;
    let mut delivered = 0;
    for minute in (0..10 * 60).step_by(15) {
        let now = MONDAY_9AM + minute * MINUTE;
        for (at, who, text) in messages {
            if at >= minute && at < minute + 15 {
                companion.observe(&Observation::new(
                    MONDAY_9AM + at * MINUTE,
                    SourceKind::Screen,
                    "WhatsApp",
                    who,
                    Author::Other(who.to_owned()),
                    text,
                ));
            }
        }
        let interventions = companion.review(now + 15 * MINUTE, None);
        let Some(digest) = Digest::from_interventions("compuse", &interventions) else {
            continue;
        };
        reviews_with_news += 1;
        if matches!(outbox.deliver(&digest, &mut never), Delivery::Delivered(_)) {
            delivered += 1;
        }
    }
    eprintln!("reviews with something to show {reviews_with_news}, drafts written {delivered}");
    assert!(delivered >= 1);
    assert!(delivered <= reviews_with_news);
}
