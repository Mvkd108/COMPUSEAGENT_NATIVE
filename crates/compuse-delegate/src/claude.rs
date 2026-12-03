use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{Executor, Job, JobReport, JobStatus, Output};

#[derive(Clone, Debug, PartialEq)]
pub struct ClaudeCode {
    pub program: PathBuf,
    pub allowed_tools: Vec<String>,
    pub max_budget_usd: Option<f64>,
    pub model: Option<String>,
}

impl Default for ClaudeCode {
    fn default() -> Self {
        Self {
            program: PathBuf::from("claude"),
            allowed_tools: Vec::new(),
            max_budget_usd: Some(2.0),
            model: None,
        }
    }
}

impl Executor for ClaudeCode {
    fn name(&self) -> &str {
        "claude"
    }

    fn program(&self) -> &Path {
        &self.program
    }

    fn arguments(&self) -> Vec<String> {
        let mut arguments: Vec<String> = [
            "-p",
            "--output-format",
            "json",
            "--permission-mode",
            "acceptEdits",
            "--permission-prompts",
            "none",
        ]
        .map(str::to_owned)
        .to_vec();
        if !self.allowed_tools.is_empty() {
            arguments.push("--allowedTools".to_owned());
            arguments.push(self.allowed_tools.join(","));
        }
        if let Some(budget) = self.max_budget_usd {
            arguments.push("--max-budget-usd".to_owned());
            arguments.push(budget.to_string());
        }
        if let Some(model) = &self.model {
            arguments.push("--model".to_owned());
            arguments.push(model.clone());
        }
        arguments
    }

    fn interpret(&self, output: &Output, job: &Job) -> JobReport {
        let parsed: Option<Value> = serde_json::from_slice(&output.stdout).ok();
        let field = |key: &str| parsed.as_ref().and_then(|value| value.get(key));
        let summary = field("result").and_then(Value::as_str).map(str::to_owned);
        let reported_error = field("is_error").and_then(Value::as_bool) == Some(true);
        let status = if output.timed_out {
            JobStatus::TimedOut
        } else if output.success != Some(true) || reported_error {
            JobStatus::Failed(
                summary
                    .clone()
                    .unwrap_or_else(|| "claude exited with an error".to_owned())
                    .chars()
                    .take(300)
                    .collect(),
            )
        } else if parsed.is_none() {
            JobStatus::Failed("claude printed no JSON result".to_owned())
        } else {
            JobStatus::Drafted
        };
        JobReport {
            executor: self.name().to_owned(),
            status,
            summary,
            session: field("session_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            cost_usd: field("total_cost_usd").and_then(Value::as_f64),
            workspace: job.workspace.clone(),
        }
    }
}
