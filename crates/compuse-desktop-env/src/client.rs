use std::time::Duration;

use compuse_agent::{Backend, BackendError, Command, ElementHandle, RawSnapshot};
use serde_json::{Value, json};

use crate::act::{PYAUTOGUI_PREFIX, pyautogui_code};
use crate::tree::{bounds_of, parse_tree};

pub struct DesktopEnvBackend {
    server: String,
    agent: ureq::Agent,
}

impl DesktopEnvBackend {
    pub fn new(server: &str, timeout: Duration) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            server: server.trim_end_matches('/').to_owned(),
            agent,
        }
    }

    fn read_json(response: ureq::http::Response<ureq::Body>) -> Result<Value, BackendError> {
        if response.status() != 200 {
            return Err(BackendError::Unavailable);
        }
        let mut response = response;
        let text = response
            .body_mut()
            .with_config()
            .limit(256 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| BackendError::Unavailable)?;
        serde_json::from_str(&text).map_err(|_| BackendError::Unavailable)
    }

    pub fn execute(&mut self, code: &str) -> Result<(), BackendError> {
        let payload = json!({
            "command": ["python", "-c", format!("{PYAUTOGUI_PREFIX}{code}")],
            "shell": false,
        });
        let response = self
            .agent
            .post(&format!("{}/execute", self.server))
            .header("content-type", "application/json")
            .send(payload.to_string())
            .map_err(|_| BackendError::Unavailable)?;
        let reply = Self::read_json(response)?;
        if reply["status"] == "success" && reply["returncode"] == 0 {
            Ok(())
        } else {
            Err(BackendError::Failed)
        }
    }
}

impl Backend for DesktopEnvBackend {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        let response = self
            .agent
            .get(&format!("{}/accessibility", self.server))
            .call()
            .map_err(|_| BackendError::Unavailable)?;
        let reply = Self::read_json(response)?;
        let xml = reply["AT"].as_str().ok_or(BackendError::Unavailable)?;
        parse_tree(xml).map_err(|_| BackendError::Unavailable)
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        let bounds = match target {
            Some(handle) => Some(bounds_of(handle).ok_or(BackendError::StaleElement)?),
            None => None,
        };
        let code = pyautogui_code(command, bounds)?;
        self.execute(&code)
    }
}
