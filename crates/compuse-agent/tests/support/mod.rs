#![allow(dead_code)]

use std::collections::VecDeque;

use compuse_agent::{
    Backend, BackendError, Capabilities, Capability, Command, ConfirmationRequest, Confirmer,
    ElementHandle, ElementStates, Planner, PlannerError, PlannerReply, PlannerRequest, RawElement,
    RawSnapshot, Risk, Role,
};

pub struct FakeApp {
    pub application: String,
    pub foreground_application: String,
    pub switch_in_background: bool,
    pub query: String,
    pub remember: bool,
    pub results: Option<String>,
    pub account_deleted: bool,
    pub performed: Vec<String>,
    pub snapshots_taken: usize,
    pub fail_perform: bool,
    pub inert_search: bool,
    pub inert_desktop: bool,
    pub injected_label: Option<String>,
    pub search_label: &'static str,
}

impl FakeApp {
    pub fn new() -> Self {
        Self {
            application: "notes.exe".to_owned(),
            foreground_application: "notes.exe".to_owned(),
            switch_in_background: false,
            query: String::new(),
            remember: false,
            results: None,
            account_deleted: false,
            performed: Vec::new(),
            snapshots_taken: 0,
            fail_perform: false,
            inert_search: false,
            inert_desktop: false,
            injected_label: None,
            search_label: "Search",
        }
    }

    fn element(
        id: u8,
        depth: u16,
        role: Role,
        name: &str,
        capabilities: &[Capability],
    ) -> RawElement {
        RawElement {
            handle: ElementHandle::new(vec![id]),
            depth,
            role,
            name: name.to_owned(),
            value: None,
            is_password: false,
            states: ElementStates::default(),
            capabilities: Capabilities::of(capabilities),
            bounds: Default::default(),
            automation_id: None,
        }
    }
}

pub const WINDOW: u8 = 1;
pub const QUERY: u8 = 2;
pub const REMEMBER: u8 = 3;
pub const SEARCH: u8 = 4;
pub const DELETE: u8 = 5;
pub const PASSWORD: u8 = 6;
pub const NEXT: u8 = 7;
pub const RESULTS: u8 = 8;
pub const INJECTED: u8 = 9;
pub const DECORATION: u8 = 10;

impl Backend for FakeApp {
    fn foreground_application(&self) -> Option<String> {
        Some(self.foreground_application.clone())
    }

    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        self.snapshots_taken += 1;
        let mut elements = vec![Self::element(WINDOW, 0, Role::Window, "Notes", &[])];
        let mut query = Self::element(
            QUERY,
            1,
            Role::Edit,
            "Search notes",
            &[Capability::SetValue, Capability::Focus],
        );
        query.value = Some(self.query.clone());
        elements.push(query);
        let mut remember = Self::element(
            REMEMBER,
            1,
            Role::CheckBox,
            "Remember me",
            &[Capability::Toggle],
        );
        remember.states.checked = Some(self.remember);
        elements.push(remember);
        elements.push(Self::element(
            SEARCH,
            1,
            Role::Button,
            self.search_label,
            &[Capability::Invoke],
        ));
        if !self.account_deleted {
            elements.push(Self::element(
                DELETE,
                1,
                Role::Button,
                "Delete account",
                &[Capability::Invoke],
            ));
        }
        let mut password = Self::element(
            PASSWORD,
            1,
            Role::Edit,
            "Password hunter2",
            &[Capability::SetValue, Capability::Focus],
        );
        password.is_password = true;
        password.value = Some("hunter2".to_owned());
        elements.push(password);
        let mut next = Self::element(NEXT, 1, Role::Button, "Next", &[Capability::Invoke]);
        next.states.enabled = false;
        elements.push(next);
        elements.push(Self::element(DECORATION, 1, Role::Pane, "", &[]));
        if let Some(results) = &self.results {
            elements.push(Self::element(RESULTS, 1, Role::Text, results, &[]));
        }
        if let Some(label) = &self.injected_label {
            elements.push(Self::element(INJECTED, 1, Role::Text, label, &[]));
        }
        Ok(RawSnapshot {
            application: self.application.clone(),
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        if self.fail_perform {
            return Err(BackendError::Failed);
        }
        let id = target.map(|handle| handle.as_bytes()[0]);
        self.performed.push(format!("{}:{:?}", command.kind(), id));
        match (id, command) {
            (Some(QUERY), Command::SetValue(text)) => self.query = text.clone(),
            (Some(REMEMBER), Command::Toggle) => self.remember = !self.remember,
            (Some(SEARCH), Command::Invoke) if !self.inert_search => {
                self.results = Some(format!("{} results for {}", self.query.len(), self.query));
            }
            (Some(DELETE), Command::Invoke) => self.account_deleted = true,
            (None, Command::SwitchApp(app)) if !self.inert_desktop => {
                self.application = app.clone();
                if !self.switch_in_background {
                    self.foreground_application = app.clone();
                }
            }
            (None, Command::ClickPoint { .. } | Command::Drag { .. }) if !self.inert_desktop => {
                self.remember = !self.remember;
            }
            (Some(SEARCH), Command::Invoke)
            | (Some(QUERY), Command::Focus)
            | (
                None,
                Command::Key(_)
                | Command::ClickPoint { .. }
                | Command::Drag { .. }
                | Command::SwitchApp(_)
                | Command::TypeText(_),
            ) => {}
            _ => return Err(BackendError::Unsupported),
        }
        Ok(())
    }
}

pub struct ScriptedPlanner {
    pub replies: VecDeque<Result<String, PlannerError>>,
    pub requests: Vec<String>,
}

impl ScriptedPlanner {
    pub fn new(replies: &[&str]) -> Self {
        Self {
            replies: replies
                .iter()
                .map(|reply| Ok((*reply).to_owned()))
                .collect(),
            requests: Vec::new(),
        }
    }
}

impl Planner for ScriptedPlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        self.requests.push(request.text.clone());
        self.replies
            .pop_front()
            .unwrap_or(Err(PlannerError::Unavailable))
            .map(PlannerReply::text)
    }
}

pub struct RecordingConfirmer {
    pub answer: bool,
    pub asked: Vec<(String, Risk, Option<String>)>,
}

impl RecordingConfirmer {
    pub fn answering(answer: bool) -> Self {
        Self {
            answer,
            asked: Vec::new(),
        }
    }
}

impl Confirmer for RecordingConfirmer {
    fn confirm(&mut self, request: &ConfirmationRequest<'_>) -> bool {
        self.asked.push((
            request.command.kind().to_owned(),
            request.risk,
            request.target_name.map(str::to_owned),
        ));
        self.answer
    }
}
