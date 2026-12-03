use std::collections::BTreeSet;

use serde_json::Value;

use crate::{Tool, Validation, validate};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RiskLevel {
    Read,
    Write,
    Destructive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Risk {
    pub level: RiskLevel,
    pub open_world: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ToolPolicy {
    trusted_servers: BTreeSet<String>,
    read_only_tools: BTreeSet<(String, String)>,
    denied_tools: BTreeSet<(String, String)>,
}

impl ToolPolicy {
    pub fn trust_server(&mut self, server: &str) {
        self.trusted_servers.insert(server.to_owned());
    }

    pub fn mark_read_only(&mut self, server: &str, tool: &str) {
        self.read_only_tools
            .insert((server.to_owned(), tool.to_owned()));
    }

    pub fn deny(&mut self, server: &str, tool: &str) {
        self.denied_tools
            .insert((server.to_owned(), tool.to_owned()));
    }

    pub fn risk(&self, tool: &Tool) -> Risk {
        let key = (tool.server.clone(), tool.name.clone());
        if self.read_only_tools.contains(&key) {
            return Risk {
                level: RiskLevel::Read,
                open_world: false,
            };
        }
        if !self.trusted_servers.contains(&tool.server) {
            return Risk {
                level: RiskLevel::Destructive,
                open_world: true,
            };
        }
        let hints = &tool.annotations;
        let level = if hints.read_only == Some(true) {
            RiskLevel::Read
        } else if hints.destructive.unwrap_or(true) {
            RiskLevel::Destructive
        } else {
            RiskLevel::Write
        };
        Risk {
            level,
            open_world: hints.open_world.unwrap_or(true),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Approved {
    pub(crate) server: String,
    pub(crate) tool: String,
    pub(crate) arguments: Value,
}

impl Approved {
    pub fn tool(&self) -> &str {
        &self.tool
    }

    pub fn server(&self) -> &str {
        &self.server
    }
}

#[derive(Debug, PartialEq)]
pub struct Pending {
    call: Approved,
    pub reason: String,
    pub risk: Risk,
}

impl Pending {
    pub fn arguments(&self) -> &Value {
        &self.call.arguments
    }

    pub fn tool(&self) -> &str {
        &self.call.tool
    }

    pub fn confirmed_by_user(self) -> Approved {
        self.call
    }
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allowed(Approved),
    NeedsConfirmation(Pending),
    Refused(String),
}

pub struct Gate<'a> {
    policy: &'a ToolPolicy,
}

impl<'a> Gate<'a> {
    pub fn new(policy: &'a ToolPolicy) -> Self {
        Self { policy }
    }

    pub fn check(&self, tool: &Tool, arguments: Value) -> Verdict {
        let key = (tool.server.clone(), tool.name.clone());
        if self.policy.denied_tools.contains(&key) {
            return Verdict::Refused(format!("{} is denied by policy", tool.name));
        }
        let validation = validate(&tool.input_schema, &arguments);
        if let Validation::Invalid(reason) = validation {
            return Verdict::Refused(reason);
        }
        let risk = self.policy.risk(tool);
        let call = Approved {
            server: tool.server.clone(),
            tool: tool.name.clone(),
            arguments,
        };
        let reason = match (&validation, risk) {
            (Validation::Unsupported(what), _) => {
                format!("the arguments could not be fully checked ({what})")
            }
            (
                _,
                Risk {
                    level: RiskLevel::Read,
                    open_world: false,
                },
            ) => return Verdict::Allowed(call),
            (_, risk) if risk.level == RiskLevel::Destructive => {
                format!("{} may change or delete data", tool.name)
            }
            (_, risk) if risk.open_world => {
                format!(
                    "{} may reach people or services outside this computer",
                    tool.name
                )
            }
            _ => format!("{} changes data", tool.name),
        };
        Verdict::NeedsConfirmation(Pending { call, reason, risk })
    }
}
