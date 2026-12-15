#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt;
use std::ptr::NonNull;

use compuse_agent::{
    Backend, BackendError, Bounds, Command, ElementHandle, ElementStates, KeyChord, RawElement,
    RawSnapshot,
};
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXUIElement,
};
use objc2_core_foundation::{CFArray, CFBoolean, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGEvent, CGEventFlags};

use crate::mapping::{self, HandleRegistry, attribute, error};

const MAX_NODES: usize = 5000;
const MAX_DEPTH: u16 = 64;
const MESSAGING_TIMEOUT_SECONDS: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachError {
    NotTrusted,
    NoFocusedApplication,
    ProcessUnavailable,
}

impl fmt::Display for AttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotTrusted => "grant Accessibility access to this program in System Settings > Privacy & Security > Accessibility",
            Self::NoFocusedApplication => "no focused application could be read",
            Self::ProcessUnavailable => "the focused application's process could not be identified",
        })
    }
}

impl std::error::Error for AttachError {}

pub(crate) fn name(text: &str) -> CFRetained<CFString> {
    CFString::from_str(text)
}

pub(crate) fn copy_attribute(
    element: &AXUIElement,
    attribute: &str,
) -> Result<CFRetained<CFType>, i32> {
    let mut value: *const CFType = std::ptr::null();
    let status =
        unsafe { element.copy_attribute_value(&name(attribute), NonNull::from(&mut value)) };
    if status.0 != error::SUCCESS {
        return Err(status.0);
    }
    NonNull::new(value.cast_mut())
        .map(|pointer| unsafe { CFRetained::from_raw(pointer) })
        .ok_or(error::NO_VALUE)
}

pub(crate) fn as_string(value: &CFType) -> Option<String> {
    value.downcast_ref::<CFString>().map(ToString::to_string)
}

fn as_bool(value: &CFType) -> Option<bool> {
    value
        .downcast_ref::<CFBoolean>()
        .map(CFBoolean::as_bool)
        .or_else(|| {
            value
                .downcast_ref::<CFNumber>()
                .and_then(CFNumber::as_i64)
                .map(|number| number != 0)
        })
}

fn as_elements(value: &CFType) -> Vec<CFRetained<AXUIElement>> {
    let Some(array) = value.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    let typed: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    typed
        .to_vec()
        .into_iter()
        .filter_map(|item| item.downcast::<AXUIElement>().ok())
        .collect()
}

struct Attributes {
    role: Option<String>,
    subrole: Option<String>,
    title: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
    focused: Option<bool>,
    selected: Option<bool>,
    expanded: Option<bool>,
    identifier: Option<String>,
    children: Vec<CFRetained<AXUIElement>>,
}

fn read_batch(element: &AXUIElement, names: &CFArray) -> Result<Attributes, i32> {
    let mut values: *const CFArray = std::ptr::null();
    let status = unsafe {
        element.copy_multiple_attribute_values(
            names,
            AXCopyMultipleAttributeOptions::empty(),
            NonNull::from(&mut values),
        )
    };
    if status.0 != error::SUCCESS {
        return Err(status.0);
    }
    let values = NonNull::new(values.cast_mut())
        .map(|pointer| unsafe { CFRetained::from_raw(pointer) })
        .ok_or(error::NO_VALUE)?;
    let values: &CFArray<CFType> = unsafe { values.cast_unchecked() };
    let at = |index: usize| values.get(index);
    Ok(Attributes {
        role: at(0).as_deref().and_then(as_string),
        subrole: at(1).as_deref().and_then(as_string),
        title: at(2).as_deref().and_then(as_string),
        description: at(3).as_deref().and_then(as_string),
        enabled: at(4).as_deref().and_then(as_bool),
        focused: at(5).as_deref().and_then(as_bool),
        selected: at(6).as_deref().and_then(as_bool),
        expanded: at(7).as_deref().and_then(as_bool),
        identifier: at(8).as_deref().and_then(as_string),
        children: at(9).as_deref().map(as_elements).unwrap_or_default(),
    })
}

fn process_name(pid: libc::pid_t) -> Option<String> {
    let mut buffer = vec![0u8; 4096];
    let length = unsafe {
        libc::proc_pidpath(
            pid,
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len() as u32,
        )
    };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    let path = String::from_utf8_lossy(&buffer[..length.min(buffer.len())]).into_owned();
    path.rsplit('/').next().map(str::to_lowercase)
}

fn backend_error(status: i32) -> BackendError {
    match status {
        error::INVALID_UI_ELEMENT => BackendError::StaleElement,
        error::ATTRIBUTE_UNSUPPORTED | error::ACTION_UNSUPPORTED | error::NOT_IMPLEMENTED => {
            BackendError::Unsupported
        }
        error::CANNOT_COMPLETE | error::API_DISABLED => BackendError::Unavailable,
        _ => BackendError::Failed,
    }
}

fn checked(status: AXError) -> Result<(), BackendError> {
    if status.0 == error::SUCCESS {
        Ok(())
    } else {
        Err(backend_error(status.0))
    }
}

pub struct MacBackend {
    application: CFRetained<AXUIElement>,
    pid: libc::pid_t,
    image_name: String,
    registry: HandleRegistry<CFRetained<AXUIElement>>,
    live: HashMap<u64, CFRetained<AXUIElement>>,
    passwords: HashMap<u64, bool>,
    batch: CFRetained<CFArray<CFString>>,
}

impl MacBackend {
    pub fn attach_frontmost() -> Result<Self, AttachError> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(AttachError::NotTrusted);
        }
        let system = unsafe { AXUIElement::new_system_wide() };
        let application = copy_attribute(&system, attribute::FOCUSED_APPLICATION)
            .ok()
            .and_then(|value| value.downcast::<AXUIElement>().ok())
            .ok_or(AttachError::NoFocusedApplication)?;
        let mut pid: libc::pid_t = 0;
        if unsafe { application.pid(NonNull::from(&mut pid)) }.0 != error::SUCCESS || pid <= 0 {
            return Err(AttachError::ProcessUnavailable);
        }
        Self::attach_to(application, pid)
    }

    pub fn attach(pid: libc::pid_t) -> Result<Self, AttachError> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(AttachError::NotTrusted);
        }
        if pid <= 0 {
            return Err(AttachError::ProcessUnavailable);
        }
        Self::attach_to(unsafe { AXUIElement::new_application(pid) }, pid)
    }

    fn attach_to(
        application: CFRetained<AXUIElement>,
        pid: libc::pid_t,
    ) -> Result<Self, AttachError> {
        let image_name = process_name(pid).ok_or(AttachError::ProcessUnavailable)?;
        let _ = unsafe { application.set_messaging_timeout(MESSAGING_TIMEOUT_SECONDS) };
        let names: Vec<CFRetained<CFString>> = attribute::BATCH
            .iter()
            .map(|attribute| name(attribute))
            .collect();
        Ok(Self {
            application,
            pid,
            image_name,
            registry: HandleRegistry::default(),
            live: HashMap::new(),
            passwords: HashMap::new(),
            batch: CFArray::from_retained_objects(&names),
        })
    }

    pub fn image_name(&self) -> &str {
        &self.image_name
    }

    pub fn pid(&self) -> libc::pid_t {
        self.pid
    }

    pub(crate) fn focused_window_title(&self) -> Option<String> {
        let window = copy_attribute(&self.application, attribute::FOCUSED_WINDOW)
            .ok()?
            .downcast::<AXUIElement>()
            .ok()?;
        copy_attribute(&window, attribute::TITLE)
            .ok()
            .and_then(|value| as_string(&value))
    }

    pub(crate) fn alive(&self) -> bool {
        process_name(self.pid).as_deref() == Some(self.image_name.as_str())
    }

    fn element(&self, handle: &ElementHandle) -> Result<&AXUIElement, BackendError> {
        let id = HandleRegistry::<CFRetained<AXUIElement>>::id(handle)
            .ok_or(BackendError::StaleElement)?;
        self.live
            .get(&id)
            .map(|element| &**element)
            .ok_or(BackendError::StaleElement)
    }

    fn set_bool(element: &AXUIElement, attribute: &str, value: bool) -> Result<(), BackendError> {
        let value: &CFType = CFBoolean::new(value);
        checked(unsafe { element.set_attribute_value(&name(attribute), value) })
    }

    fn press(element: &AXUIElement) -> Result<(), BackendError> {
        checked(unsafe { element.perform_action(&name(mapping::PRESS_ACTION)) })
    }

    fn send_keys(&self, chord: &KeyChord) -> Result<(), BackendError> {
        let key = mapping::virtual_key(chord.key).ok_or(BackendError::Unsupported)?;
        let flags = CGEventFlags(mapping::event_flags(chord));
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, key, down).ok_or(BackendError::Failed)?;
            CGEvent::set_flags(Some(&event), flags);
            CGEvent::post_to_pid(self.pid, Some(&event));
        }
        Ok(())
    }
}

impl Backend for MacBackend {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        if !self.alive() {
            return Err(BackendError::Unavailable);
        }
        let root = copy_attribute(&self.application, attribute::FOCUSED_WINDOW)
            .ok()
            .and_then(|value| value.downcast::<AXUIElement>().ok())
            .unwrap_or_else(|| self.application.clone());
        let mut elements = Vec::new();
        let mut live = HashMap::new();
        let mut passwords = HashMap::new();
        let mut pending = vec![(root, 0u16)];
        let mut visited = 0usize;
        while let Some((element, depth)) = pending.pop() {
            visited += 1;
            if visited > MAX_NODES {
                break;
            }
            let Ok(attributes) = read_batch(&element, self.batch.as_opaque()) else {
                continue;
            };
            let role = attributes.role.clone().unwrap_or_default();
            let password = mapping::is_password(attributes.subrole.as_deref());
            let value = (!password && mapping::holds_value(&role))
                .then(|| copy_attribute(&element, attribute::VALUE).ok())
                .flatten();
            let text_value = value.as_deref().and_then(as_string);
            let number = value
                .as_deref()
                .and_then(|value| value.downcast_ref::<CFNumber>())
                .and_then(CFNumber::as_i64);
            let handle = self.registry.assign(&element);
            let id = HandleRegistry::<CFRetained<AXUIElement>>::id(&handle).unwrap_or(0);
            let label = attributes
                .title
                .clone()
                .filter(|title| !title.is_empty())
                .or(attributes.description.clone())
                .unwrap_or_default();
            elements.push(RawElement {
                handle,
                depth,
                role: mapping::role_for(&role),
                name: if password { String::new() } else { label },
                value: if password || !mapping::is_editable(&role) {
                    None
                } else {
                    Some(text_value.unwrap_or_default())
                },
                is_password: password,
                states: ElementStates {
                    enabled: attributes.enabled.unwrap_or(true),
                    focused: attributes.focused.unwrap_or(false),
                    checked: mapping::checked_from_value(&role, number),
                    expanded: attributes.expanded,
                    selected: attributes.selected,
                },
                capabilities: mapping::capabilities(
                    &role,
                    password,
                    attributes.selected.is_some(),
                    attributes.expanded.is_some(),
                ),
                bounds: Bounds::default(),
                automation_id: attributes.identifier.clone(),
            });
            passwords.insert(id, password);
            live.insert(id, element);
            if depth < MAX_DEPTH {
                for child in attributes.children.into_iter().rev() {
                    pending.push((child, depth + 1));
                }
            }
        }
        self.registry.retain(&live);
        self.live = live;
        self.passwords = passwords;
        Ok(RawSnapshot {
            application: self.image_name.clone(),
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        if !self.alive() {
            return Err(BackendError::Unavailable);
        }
        if let Command::Key(chord) = command {
            return self.send_keys(chord);
        }
        let handle = target.ok_or(BackendError::StaleElement)?;
        let id = HandleRegistry::<CFRetained<AXUIElement>>::id(handle)
            .ok_or(BackendError::StaleElement)?;
        let element = self.element(handle)?;
        match command {
            Command::Invoke | Command::Toggle => Self::press(element),
            Command::Select => {
                Self::set_bool(element, attribute::SELECTED, true).or_else(|_| Self::press(element))
            }
            Command::Expand => {
                Self::set_bool(element, attribute::EXPANDED, true).or_else(|_| Self::press(element))
            }
            Command::Collapse => Self::set_bool(element, attribute::EXPANDED, false)
                .or_else(|_| Self::press(element)),
            Command::Focus => Self::set_bool(element, attribute::FOCUSED, true),
            Command::SetValue(text) => {
                if self.passwords.get(&id).copied().unwrap_or(true) {
                    return Err(BackendError::Unsupported);
                }
                let value: &CFType = &CFString::from_str(text);
                checked(unsafe { element.set_attribute_value(&name(attribute::VALUE), value) })
            }
            Command::Scroll(_)
            | Command::ScrollIntoView
            | Command::Key(_)
            | Command::Navigate(_)
            | Command::Tool { .. }
            | Command::ClickPoint { .. }
            | Command::Drag { .. }
            | Command::SwitchApp(_) => Err(BackendError::Unsupported),
        }
    }
}
