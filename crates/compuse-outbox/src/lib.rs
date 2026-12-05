use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use compuse_companion::Intervention;
use compuse_mcp::{CallOutcome, Client, Gate, RiskLevel, Tool, ToolPolicy, Transport, Verdict};
use serde_json::{Map, Value};

pub const MAX_BODY_CHARS: usize = 4000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub tool: String,
    pub title_field: Option<String>,
    pub body_field: String,
    pub fixed: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest {
    pub title: String,
    pub body: String,
    pub items: Vec<u64>,
}

impl Digest {
    pub fn from_interventions(heading: &str, interventions: &[Intervention]) -> Option<Self> {
        if interventions.is_empty() {
            return None;
        }
        let mut body = String::new();
        for intervention in interventions {
            let line = format!("- {}\n", single_line(&intervention.message));
            if body.chars().count() + line.chars().count() > MAX_BODY_CHARS {
                body.push_str("- …more in compuse\n");
                break;
            }
            body.push_str(&line);
        }
        let count = interventions.len();
        Some(Self {
            title: format!(
                "{heading}: {count} thing{} to look at",
                if count == 1 { "" } else { "s" }
            ),
            body,
            items: interventions
                .iter()
                .map(|intervention| intervention.item)
                .collect(),
        })
    }

    fn fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.body.hash(&mut hasher);
        hasher.finish()
    }
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, PartialEq)]
pub enum Delivery {
    Delivered(CallOutcome),
    Unchanged,
    Declined(String),
    Refused(String),
    Failed(String),
}

pub struct Outbox<T: Transport> {
    client: Client<T>,
    tool: Tool,
    destination: Destination,
    policy: ToolPolicy,
    last: Option<u64>,
}

impl<T: Transport> Outbox<T> {
    pub fn open(
        mut client: Client<T>,
        destination: Destination,
        policy: ToolPolicy,
    ) -> Result<Self, String> {
        let tool = client
            .list_tools()
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|tool| tool.name == destination.tool)
            .ok_or_else(|| format!("the server has no tool named {}", destination.tool))?;
        Ok(Self {
            client,
            tool,
            destination,
            policy,
            last: None,
        })
    }

    pub fn arguments(&self, digest: &Digest) -> Value {
        let mut arguments = self.destination.fixed.clone();
        if let Some(field) = &self.destination.title_field {
            arguments.insert(field.clone(), Value::String(digest.title.clone()));
        }
        arguments.insert(
            self.destination.body_field.clone(),
            Value::String(digest.body.clone()),
        );
        Value::Object(arguments)
    }

    pub fn deliver(&mut self, digest: &Digest, confirm: &mut dyn FnMut(&str) -> bool) -> Delivery {
        let fingerprint = digest.fingerprint();
        if self.last == Some(fingerprint) {
            return Delivery::Unchanged;
        }
        let approved = match Gate::new(&self.policy).check(&self.tool, self.arguments(digest)) {
            Verdict::Allowed(call) => call,
            Verdict::Refused(reason) => return Delivery::Refused(reason),
            Verdict::NeedsConfirmation(pending)
                if pending.risk.level == RiskLevel::Write && !pending.risk.open_world =>
            {
                pending.confirmed_by_user()
            }
            Verdict::NeedsConfirmation(pending) => {
                if !confirm(&pending.reason) {
                    return Delivery::Declined(pending.reason);
                }
                pending.confirmed_by_user()
            }
        };
        match self.client.call_tool(&approved) {
            Ok(outcome) if !outcome.is_error && !outcome.input_required => {
                self.last = Some(fingerprint);
                Delivery::Delivered(outcome)
            }
            Ok(_) => Delivery::Failed(format!("{} reported an error", self.tool.name)),
            Err(error) => Delivery::Failed(error.to_string()),
        }
    }
}
