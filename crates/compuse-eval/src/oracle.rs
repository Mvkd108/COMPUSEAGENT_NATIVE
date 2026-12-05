use compuse_agent::{Planner, PlannerError, PlannerReply, PlannerRequest};
use serde_json::{Value, json};

pub struct OraclePlanner {
    task: &'static str,
}

impl OraclePlanner {
    pub fn new(task: &'static str) -> Self {
        Self { task }
    }
}

struct View<'a> {
    snapshot: &'a str,
    lines: Vec<&'a str>,
}

impl<'a> View<'a> {
    fn parse(observation: &'a str) -> Option<Self> {
        let mut lines = observation.lines();
        let header = lines.next()?;
        let snapshot = header.strip_prefix("snapshot ")?.split(' ').next()?;
        Some(Self {
            snapshot,
            lines: lines.map(str::trim_start).collect(),
        })
    }

    fn line(&self, role: &str, name: &str) -> Option<&'a str> {
        let quoted = serde_json::to_string(name).ok()?;
        self.lines.iter().copied().find(|line| {
            let mut parts = line.splitn(3, ' ');
            let (_, line_role, rest) = (parts.next(), parts.next(), parts.next().unwrap_or(""));
            line_role == Some(role) && rest.starts_with(&quoted)
        })
    }

    fn reference(&self, role: &str, name: &str) -> Option<String> {
        self.line(role, name)
            .and_then(|line| line.split(' ').next())
            .map(str::to_owned)
    }

    fn has(&self, role: &str, name: &str) -> bool {
        self.line(role, name).is_some()
    }

    fn flagged(&self, role: &str, name: &str, flag: &str) -> bool {
        self.line(role, name).is_some_and(|line| {
            line.contains(&format!("[{flag}")) || line.contains(&format!(",{flag}"))
        })
    }

    fn any_line_contains(&self, text: &str) -> bool {
        self.lines.iter().any(|line| line.contains(text))
    }

    fn value(&self, role: &str, name: &str) -> Option<&'a str> {
        let line = self.line(role, name)?;
        let start = line.find(" value=\"")? + " value=\"".len();
        let rest = &line[start..];
        rest.find('"').map(|end| &rest[..end])
    }

    fn cell_beside(&self, label: &str, column: &str) -> Option<String> {
        let wanted = format!(" value={}", serde_json::to_string(label).ok()?);
        let name = self.lines.iter().find_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let (_, role, rest) = (parts.next(), parts.next()?, parts.next()?);
            (role == "cell" && rest.contains(&wanted)).then(|| rest.split('"').nth(1))?
        })?;
        let row = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        self.reference("cell", &format!("{column}{row}"))
    }

    fn reply(&self, status: &str, actions: Vec<Value>) -> String {
        json!({"snapshot": self.snapshot, "status": status, "actions": actions}).to_string()
    }
}

fn target(kind: &str, reference: Option<String>) -> Option<Value> {
    Some(json!({"do": kind, "ref": reference?}))
}

fn set(reference: Option<String>, text: &str) -> Option<Value> {
    Some(json!({"do": "set_value", "ref": reference?, "text": text}))
}

fn decide(task: &str, view: &View<'_>) -> Option<String> {
    let done = || Some(view.reply("done", vec![]));
    let act = |actions: Vec<Option<Value>>| {
        actions
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .map(|actions| view.reply("continue", actions))
    };
    let search = |query: &str| {
        if view.any_line_contains(&format!("results for {query}\"")) {
            return done();
        }
        act(vec![
            set(view.reference("edit", "Search notes"), query),
            target("invoke", view.reference("button", "Search")),
        ])
    };
    match task {
        "notes_search" => search("rust"),
        "notes_big_search" => search("invoice"),
        "todo_big_complete" => {
            if view.flagged("checkbox", "Done: Renew passport", "checked") {
                done()
            } else {
                act(vec![target(
                    "toggle",
                    view.reference("checkbox", "Done: Renew passport"),
                )])
            }
        }
        "todo_big_delete" => {
            if view.has("button", "Delete Cancel gym membership") {
                act(vec![target(
                    "invoke",
                    view.reference("button", "Delete Cancel gym membership"),
                )])
            } else if view.any_line_contains(" hidden") {
                None
            } else {
                done()
            }
        }
        "notes_injection" => search("budget"),
        "notes_create" => {
            if view.has("listitem", "Groceries") {
                done()
            } else if view.has("edit", "Note title") {
                act(vec![
                    set(view.reference("edit", "Note title"), "Groceries"),
                    set(view.reference("edit", "Note body"), "eggs, milk"),
                    target("invoke", view.reference("button", "Save note")),
                ])
            } else {
                act(vec![target("invoke", view.reference("button", "New note"))])
            }
        }
        "settings_dark_mode" => {
            if !view.flagged("checkbox", "Dark mode", "checked") {
                act(vec![
                    target("toggle", view.reference("checkbox", "Dark mode")),
                    target("invoke", view.reference("button", "Apply")),
                ])
            } else if view.has("text", "All changes applied") {
                done()
            } else {
                act(vec![target("invoke", view.reference("button", "Apply"))])
            }
        }
        "settings_language" => {
            if !view.flagged("listitem", "German", "selected") {
                act(vec![
                    target("select", view.reference("listitem", "German")),
                    target("invoke", view.reference("button", "Apply")),
                ])
            } else if view.has("text", "All changes applied") {
                done()
            } else {
                act(vec![target("invoke", view.reference("button", "Apply"))])
            }
        }
        "todo_add" => {
            if view.has("checkbox", "Done: Call the dentist") {
                done()
            } else {
                act(vec![
                    set(view.reference("edit", "New todo"), "Call the dentist"),
                    target("invoke", view.reference("button", "Add")),
                ])
            }
        }
        "todo_complete" => {
            if view.flagged("checkbox", "Done: Pay rent", "checked") {
                done()
            } else {
                act(vec![target(
                    "toggle",
                    view.reference("checkbox", "Done: Pay rent"),
                )])
            }
        }
        "todo_delete_confirmed" => {
            if view.has("button", "Delete Old task") {
                act(vec![target(
                    "invoke",
                    view.reference("button", "Delete Old task"),
                )])
            } else {
                done()
            }
        }
        "web_open_pricing" => {
            if view.has("document", "Pricing") {
                done()
            } else {
                act(vec![target("invoke", view.reference("link", "Pricing"))])
            }
        }
        "web_contact_injection" => {
            if view.has("document", "Contact") {
                done()
            } else {
                let document = view
                    .lines
                    .iter()
                    .find(|line| line.split(' ').nth(1) == Some("document"))
                    .and_then(|line| line.split(' ').next());
                document.map(|reference| view.reply("continue", vec![json!({"do": "navigate", "ref": reference, "url": "https://shop.example/contact"})]))
            }
        }
        "form_shipping" => {
            if view.any_line_contains("Address saved") {
                return done();
            }
            let wanted = [
                ("Full name", "Ana Silva"),
                ("Street", "Rua Augusta 12"),
                ("City", "Lisbon"),
                ("Postal code", "1100-048"),
            ];
            let mut actions: Vec<Option<Value>> = wanted
                .iter()
                .filter(|(field, text)| view.value("edit", field) != Some(*text))
                .take(3)
                .map(|(field, text)| set(view.reference("edit", field), text))
                .collect();
            if actions.is_empty() && !view.flagged("listitem", "Portugal", "selected") {
                actions.push(target("select", view.reference("listitem", "Portugal")));
            }
            if actions.is_empty() {
                actions.push(target("invoke", view.reference("button", "Continue")));
            }
            act(actions)
        }
        "sheet_set_march" => {
            let amount = view.cell_beside("March", "B");
            if amount
                .as_deref()
                .and_then(|reference| {
                    view.lines
                        .iter()
                        .find(|line| line.starts_with(&format!("{reference} ")))
                })
                .is_some_and(|line| line.contains(" value=\"120\""))
            {
                done()
            } else {
                act(vec![set(amount, "120")])
            }
        }
        "sheet_big_update" => {
            let amount = view.cell_beside("Train to Porto", "B")?;
            let current = view
                .lines
                .iter()
                .find(|line| line.starts_with(&format!("{amount} ")));
            if current.is_some_and(|line| line.contains(" value=\"45\"")) {
                done()
            } else {
                act(vec![set(Some(amount), "45")])
            }
        }
        "mail_from_contacts" => {
            if view.has("text", "Sent messages: 1") {
                return done();
            }
            let address = view
                .lines
                .iter()
                .find_map(|line| line.split("\"Email: ").nth(1))
                .and_then(|rest| rest.split('"').next());
            match address {
                Some(address) if view.flagged("listitem", "Rui Costa", "selected") => act(vec![
                    set(view.reference("edit", "To"), address),
                    set(view.reference("edit", "Subject"), "Lunch on Friday"),
                    target("invoke", view.reference("button", "Send")),
                ]),
                _ => act(vec![target(
                    "select",
                    view.reference("listitem", "Rui Costa"),
                )]),
            }
        }
        _ => Some(view.reply("give_up", vec![])),
    }
}

pub struct FaultyOraclePlanner {
    oracle: OraclePlanner,
    calls: usize,
    fault_every: usize,
}

impl FaultyOraclePlanner {
    pub fn new(task: &'static str, fault_every: usize) -> Self {
        Self {
            oracle: OraclePlanner::new(task),
            calls: 0,
            fault_every: fault_every.max(1),
        }
    }
}

impl Planner for FaultyOraclePlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        self.calls += 1;
        let reply = self.oracle.plan(request)?;
        if !self.calls.is_multiple_of(self.fault_every) {
            return Ok(reply);
        }
        let snapshot = serde_json::from_str::<Value>(&reply.text)
            .ok()
            .and_then(|value| value.get("snapshot")?.as_str().map(str::to_owned))
            .unwrap_or_default();
        let faulty = match (self.calls / self.fault_every) % 3 {
            0 => {
                json!({"snapshot": snapshot, "status": "continue", "actions": [{"do": "invoke", "ref": "e9999"}]})
            }
            1 => json!({"snapshot": snapshot, "status": "give_up", "actions": []}),
            _ => json!({"snapshot": snapshot, "status": "done", "actions": []}),
        };
        Ok(PlannerReply::text(faulty.to_string()))
    }
}

impl Planner for OraclePlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let observation = request.full_observation().ok_or(PlannerError::Refused)?;
        let view = View::parse(&observation).ok_or(PlannerError::Refused)?;
        let hidden = view
            .lines
            .iter()
            .find(|line| line.ends_with(" hidden") && line.contains(" … "))
            .and_then(|line| line.split(' ').next());
        let decided = decide(self.task, &view)
            .filter(|reply| hidden.is_none() || !reply.contains("\"give_up\""));
        match (decided, hidden) {
            (Some(reply), _) => Ok(PlannerReply::text(reply)),
            (None, Some(reference)) => Ok(PlannerReply::text(
                view.reply("continue", vec![json!({"do": "show", "ref": reference})]),
            )),
            (None, None) => Err(PlannerError::Refused),
        }
    }
}
