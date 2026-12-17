use std::io::Write;
use std::process::{Command, Stdio};

use compuse_agent::{Planner, PlannerError, PlannerReply, PlannerRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliBrain {
    Claude,
    Codex,
    Gemini,
}

impl CliBrain {
    pub fn binary(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "claude-cli",
            Self::Codex => "codex-cli",
            Self::Gemini => "gemini-cli",
        }
    }
}

pub struct CliSubprocessPlanner {
    brain: CliBrain,
    model: Option<String>,
}

impl CliSubprocessPlanner {
    pub fn new(brain: CliBrain, model: Option<String>) -> Self {
        Self { brain, model }
    }

    fn build_prompt(request: &PlannerRequest) -> String {
        format!(
            "{}\n\n{}\n\nRespond with ONLY the single strict JSON object and nothing else.",
            request.system, request.text
        )
    }

    fn extract_json_object(raw: &str) -> String {
        let trimmed = raw.trim();
        if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}'))
            && end > start
        {
            return trimmed[start..=end].to_owned();
        }
        trimmed.to_owned()
    }
}

impl Planner for CliSubprocessPlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let prompt = Self::build_prompt(request);
        let mut cmd = Command::new(self.brain.binary());
        match self.brain {
            CliBrain::Claude => {
                cmd.args(["-p", "--output-format", "text"]);
                if let Some(model) = &self.model {
                    cmd.args(["--model", model]);
                }
            }
            CliBrain::Codex => {
                cmd.args(["exec", "-"]);
                if let Some(model) = &self.model {
                    cmd.args(["--model", model]);
                }
            }
            CliBrain::Gemini => {
                cmd.args(["-p", ""]);
                if let Some(model) = &self.model {
                    cmd.args(["-m", model]);
                }
            }
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|_| PlannerError::Unavailable)?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt.as_bytes());
        }
        let output = child
            .wait_with_output()
            .map_err(|_| PlannerError::Unavailable)?;
        if !output.status.success() {
            return Err(PlannerError::Rejected);
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        let json = Self::extract_json_object(&raw);
        if json.is_empty() {
            return Err(PlannerError::Rejected);
        }
        Ok(PlannerReply::text(json))
    }
}

#[cfg(test)]
mod tests {
    use super::CliSubprocessPlanner;

    #[test]
    fn extract_json_object_strips_markdown_fences() {
        let raw = "```json\n{\"snapshot\":\"s1\",\"status\":\"done\",\"actions\":[]}\n```";
        assert_eq!(
            CliSubprocessPlanner::extract_json_object(raw),
            r#"{"snapshot":"s1","status":"done","actions":[]}"#
        );
    }
}
