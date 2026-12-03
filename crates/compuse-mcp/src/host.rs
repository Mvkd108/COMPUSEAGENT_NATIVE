use compuse_agent::{Risk, ToolCheck, ToolHost, ToolSpec};
use serde_json::Value;

use crate::{Client, Gate, Pending, RiskLevel, Tool, ToolPolicy, Transport, Verdict};

pub struct McpToolHost<T: Transport> {
    clients: Vec<Client<T>>,
    tools: Vec<(usize, String, Tool)>,
    policy: ToolPolicy,
}

impl<T: Transport> McpToolHost<T> {
    pub fn new(mut clients: Vec<Client<T>>, policy: ToolPolicy) -> Result<Self, crate::McpError> {
        let mut tools = Vec::new();
        for (index, client) in clients.iter_mut().enumerate() {
            for tool in client.list_tools()? {
                tools.push((index, format!("{}.{}", client.server(), tool.name), tool));
            }
        }
        Ok(Self {
            clients,
            tools,
            policy,
        })
    }

    fn find(&self, name: &str) -> Option<&(usize, String, Tool)> {
        self.tools.iter().find(|(_, full, _)| full == name)
    }

    fn verdict(&self, name: &str, arguments: &str) -> Result<(usize, Verdict), String> {
        let (client, _, tool) = self.find(name).ok_or_else(|| format!("no tool {name}"))?;
        let arguments: Value =
            serde_json::from_str(arguments).map_err(|_| "arguments are not JSON".to_owned())?;
        Ok((*client, Gate::new(&self.policy).check(tool, arguments)))
    }
}

fn agent_risk(pending: &Pending) -> Risk {
    match (pending.risk.level, pending.risk.open_world) {
        (RiskLevel::Destructive, _) => Risk::Destructive,
        _ => Risk::External,
    }
}

pub fn signature(schema: &Value) -> String {
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|properties| {
            properties
                .iter()
                .map(|(name, property)| {
                    let kind = property
                        .get("type")
                        .and_then(Value::as_str)
                        .or_else(|| property.get("enum").map(|_| "enum"))
                        .unwrap_or("any");
                    let optional = if required.contains(&name.as_str()) {
                        ""
                    } else {
                        "?"
                    };
                    format!("{name}{optional}:{kind}")
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

impl<T: Transport> ToolHost for McpToolHost<T> {
    fn catalog(&self) -> Vec<ToolSpec> {
        self.tools
            .iter()
            .map(|(_, full, tool)| ToolSpec {
                name: full.clone(),
                summary: tool
                    .description
                    .as_deref()
                    .unwrap_or_default()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(120)
                    .collect(),
                arguments: signature(&tool.input_schema),
            })
            .collect()
    }

    fn check(&self, name: &str, arguments: &str) -> ToolCheck {
        match self.verdict(name, arguments) {
            Err(reason) => ToolCheck::Refused(reason),
            Ok((_, Verdict::Allowed(_))) => ToolCheck::Allowed,
            Ok((_, Verdict::Refused(reason))) => ToolCheck::Refused(reason),
            Ok((_, Verdict::NeedsConfirmation(pending))) => ToolCheck::NeedsConfirmation {
                risk: agent_risk(&pending),
                reason: pending.reason,
            },
        }
    }

    fn call(&mut self, name: &str, arguments: &str, confirmed: bool) -> Result<String, String> {
        let (client, verdict) = self.verdict(name, arguments)?;
        let approved = match verdict {
            Verdict::Allowed(approved) => approved,
            Verdict::NeedsConfirmation(pending) if confirmed => pending.confirmed_by_user(),
            Verdict::NeedsConfirmation(_) => return Err("needs the user's confirmation".to_owned()),
            Verdict::Refused(reason) => return Err(reason),
        };
        let outcome = self.clients[client]
            .call_tool(&approved)
            .map_err(|error| error.to_string())?;
        let mut text = outcome.content.join("\n");
        if let Some(structured) = &outcome.structured {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&structured.to_string());
        }
        if outcome.is_error {
            Err(format!("the tool reported an error: {text}"))
        } else if outcome.input_required {
            Err("the tool asked for input, which is not supported".to_owned())
        } else {
            Ok(text)
        }
    }
}
