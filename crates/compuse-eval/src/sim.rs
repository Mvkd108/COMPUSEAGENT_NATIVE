use compuse_agent::{
    Backend, BackendError, Bounds, Capabilities, Capability, Command, ElementHandle, ElementStates,
    KeyChord, RawElement, RawSnapshot, Role,
};

#[derive(Clone, Debug)]
pub struct Widget {
    pub id: u32,
    pub depth: u16,
    pub role: Role,
    pub name: String,
    pub value: Option<String>,
    pub password: bool,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    pub capabilities: Vec<Capability>,
}

impl Widget {
    pub fn new(
        id: u32,
        depth: u16,
        role: Role,
        name: impl Into<String>,
        capabilities: &[Capability],
    ) -> Self {
        Self {
            id,
            depth,
            role,
            name: name.into(),
            value: None,
            password: false,
            enabled: true,
            checked: None,
            expanded: None,
            selected: None,
            capabilities: capabilities.to_vec(),
        }
    }

    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }
}

pub trait SimulatedApp {
    fn application(&self) -> &str;
    fn widgets(&self) -> Vec<Widget>;
    fn act(&mut self, id: u32, command: &Command) -> Result<(), BackendError>;
    fn key(&mut self, focused: Option<u32>, chord: &KeyChord) -> Result<(), BackendError>;
}

pub struct SimBackend<A> {
    pub app: A,
    focused: Option<u32>,
}

impl<A> SimBackend<A> {
    pub fn new(app: A) -> Self {
        Self { app, focused: None }
    }
}

fn handle(id: u32) -> ElementHandle {
    ElementHandle::new(id.to_le_bytes().to_vec())
}

fn id_of(handle: &ElementHandle) -> Option<u32> {
    handle.as_bytes().try_into().ok().map(u32::from_le_bytes)
}

impl<A: SimulatedApp> Backend for SimBackend<A> {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        let elements = self
            .app
            .widgets()
            .into_iter()
            .map(|widget| RawElement {
                handle: handle(widget.id),
                depth: widget.depth,
                role: widget.role,
                name: widget.name,
                value: if widget.password { None } else { widget.value },
                is_password: widget.password,
                states: ElementStates {
                    enabled: widget.enabled,
                    focused: self.focused == Some(widget.id),
                    checked: widget.checked,
                    expanded: widget.expanded,
                    selected: widget.selected,
                },
                capabilities: Capabilities::of(&widget.capabilities),
                bounds: Bounds::default(),
                automation_id: None,
            })
            .collect();
        Ok(RawSnapshot {
            application: self.app.application().to_owned(),
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        if let Command::Key(chord) = command {
            return self.app.key(self.focused, chord);
        }
        let id = target.and_then(id_of).ok_or(BackendError::StaleElement)?;
        if !self.app.widgets().iter().any(|widget| widget.id == id) {
            return Err(BackendError::StaleElement);
        }
        if *command == Command::Focus {
            self.focused = Some(id);
            return Ok(());
        }
        self.app.act(id, command)
    }
}
