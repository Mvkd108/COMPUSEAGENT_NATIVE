use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{Executor, Job, JobReport, JobStatus, Output};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Codex {
    pub program: PathBuf,
    pub model: Option<String>,
}

impl Default for Codex {
    fn default() -> Self {
        Self {
            program: PathBuf::from("codex"),
            model: None,
        }
    }
}

impl Executor for Codex {
    fn name(&self) -> &str {
        "codex"
    }

    fn program(&self) -> &Path {
        &self.program
    }

    fn arguments(&self) -> Vec<String> {
        let mut arguments: Vec<String> = [
            "exec",
            "--json",
            "--sandbox",
            "workspace-write",
            "--skip-git-repo-check",
        ]
        .map(str::to_owned)
        .to_vec();
        if let Some(model) = &self.model {
            arguments.push("--model".to_owned());
            arguments.push(model.clone());
        }
        arguments.push("-".to_owned());
        arguments
    }

    fn interpret(&self, output: &Output, job: &Job) -> JobReport {
        let mut summary = None;
        let mut session = None;
        let mut failure = None;
        let mut completed = false;
        for line in output.stdout.split(|byte| *byte == b'\n') {
            let Ok(event) = serde_json::from_slice::<Value>(line) else {
                continue;
            };
            let text = |key: &str| event.get(key).and_then(Value::as_str).map(str::to_owned);
            match event.get("type").and_then(Value::as_str) {
                Some("thread.started") => session = text("thread_id"),
                Some("item.completed") => {
                    let item = event.get("item");
                    if item
                        .and_then(|item| item.get("type"))
                        .and_then(Value::as_str)
                        == Some("agent_message")
                    {
                        summary = item
                            .and_then(|item| item.get("text"))
                            .and_then(Value::as_str)
                            .map(str::to_owned);
                    }
                }
                Some("turn.completed") => completed = true,
                Some("turn.failed" | "error") => {
                    failure = Some(
                        event
                            .get("error")
                            .and_then(|error| error.get("message").or(Some(error)))
                            .and_then(Value::as_str)
                            .or_else(|| event.get("message").and_then(Value::as_str))
                            .unwrap_or("codex reported an error")
                            .chars()
                            .take(300)
                            .collect(),
                    );
                }
                _ => {}
            }
        }
        let status = if output.timed_out {
            JobStatus::TimedOut
        } else if let Some(reason) = failure {
            JobStatus::Failed(reason)
        } else if output.success != Some(true) {
            JobStatus::Failed("codex exited with an error".to_owned())
        } else if !completed {
            JobStatus::Failed("codex did not report a completed turn".to_owned())
        } else {
            JobStatus::Drafted
        };
        JobReport {
            executor: self.name().to_owned(),
            status,
            summary,
            session,
            cost_usd: None,
            workspace: job.workspace.clone(),
        }
    }
}
