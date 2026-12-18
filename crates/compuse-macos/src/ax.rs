#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use compuse_agent::{
    Backend, BackendError, Bounds, Command, ElementHandle, ElementStates, KeyChord, RawElement,
    RawSnapshot, Risk, Role, is_credential_field, is_payment_card_field,
};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    NSWorkspace,
};
#[allow(deprecated)]
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXUIElement, AXValue, AXValueType,
    GetFrontProcess, GetProcessPID,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFEqual, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton,
    CGPreflightPostEventAccess,
};

use crate::mapping::{self, HandleRegistry, attribute, error};

const MAX_NODES: usize = 5000;
const MAX_DEPTH: u16 = 64;
const MESSAGING_TIMEOUT_SECONDS: f32 = 2.0;
const MOUSE_EVENT_INTERVAL: Duration = Duration::from_millis(5);
const MOUSE_DRAG_INTERVAL: Duration = Duration::from_millis(20);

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
    copy_named_attribute(element, &name(attribute))
}

fn copy_named_attribute(
    element: &AXUIElement,
    attribute: &CFString,
) -> Result<CFRetained<CFType>, i32> {
    let mut value: *const CFType = std::ptr::null();
    let status = unsafe { element.copy_attribute_value(attribute, NonNull::from(&mut value)) };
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
        .iter()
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
    bounds: Option<CGRect>,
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
        bounds: at(10)
            .as_deref()
            .and_then(|position| position.downcast_ref::<AXValue>())
            .zip(
                at(11)
                    .as_deref()
                    .and_then(|size| size.downcast_ref::<AXValue>()),
            )
            .and_then(|(position, size)| ax_rect(position, size)),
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

fn rect_for(element: &AXUIElement) -> Option<CGRect> {
    let position = copy_attribute(element, "AXPosition")
        .ok()?
        .downcast::<AXValue>()
        .ok()?;
    let size = copy_attribute(element, "AXSize")
        .ok()?
        .downcast::<AXValue>()
        .ok()?;
    ax_rect(&position, &size)
}

fn ax_rect(position: &AXValue, size: &AXValue) -> Option<CGRect> {
    let mut origin = CGPoint::default();
    let mut dimensions = CGSize::default();
    if !unsafe {
        position.value(AXValueType::CGPoint, NonNull::from(&mut origin).cast())
            && size.value(AXValueType::CGSize, NonNull::from(&mut dimensions).cast())
    } || ![origin.x, origin.y, dimensions.width, dimensions.height]
        .into_iter()
        .all(f64::is_finite)
        || dimensions.width < 1.0
        || dimensions.height < 1.0
    {
        return None;
    }
    Some(CGRect::new(origin, dimensions))
}

#[allow(deprecated)]
fn frontmost_pid() -> Option<i32> {
    let mut process = std::mem::MaybeUninit::uninit();
    if unsafe { GetFrontProcess(process.as_mut_ptr()) } != 0 {
        return None;
    }
    let mut pid = 0;
    (unsafe { GetProcessPID(process.as_ptr(), &mut pid) } == 0 && pid > 0).then_some(pid)
}

fn is_secure_text(role: &str, subrole: Option<&str>) -> bool {
    mapping::is_password(Some(role)) || mapping::is_password(subrole)
}

fn is_read_only_label(role: &str) -> bool {
    matches!(role, "AXStaticText" | "AXHeading")
}

fn sensitivity_role(role: &str) -> Role {
    match role {
        "AXPopUpButton" => Role::ComboBox,
        "AXRadioGroup" => Role::RadioButton,
        _ => mapping::role_for(role),
    }
}

fn is_sensitive_field<'a>(
    role: &str,
    subrole: Option<&str>,
    labels: impl IntoIterator<Item = &'a str>,
) -> bool {
    let role_for_label = sensitivity_role(role);
    is_secure_text(role, subrole)
        || labels.into_iter().any(|label| {
            is_payment_card_field(role_for_label, label)
                || is_credential_field(role_for_label, label)
        })
}

fn is_sensitive(element: &AXUIElement) -> bool {
    let role = copy_attribute(element, attribute::ROLE)
        .ok()
        .and_then(|value| as_string(&value))
        .unwrap_or_default();
    let subrole = copy_attribute(element, attribute::SUBROLE)
        .ok()
        .and_then(|value| as_string(&value));
    let labels = [attribute::TITLE, attribute::DESCRIPTION].map(|name| {
        copy_attribute(element, name)
            .ok()
            .and_then(|value| as_string(&value))
    });
    is_sensitive_field(
        &role,
        subrole.as_deref(),
        labels.iter().filter_map(Option::as_deref),
    )
}

fn snapshot_text_value(role: &str, sensitive: bool, text: Option<String>) -> Option<String> {
    if sensitive {
        None
    } else if mapping::is_editable(role) {
        Some(text.unwrap_or_default())
    } else if role == "AXStaticText" {
        text
    } else {
        None
    }
}

fn hit_at(point: CGPoint) -> Result<CFRetained<AXUIElement>, BackendError> {
    let system = unsafe { AXUIElement::new_system_wide() };
    let mut hit = std::ptr::null();
    checked(unsafe {
        system.copy_element_at_position(point.x as f32, point.y as f32, NonNull::from(&mut hit))
    })?;
    NonNull::new(hit.cast_mut())
        .map(|hit| unsafe { CFRetained::from_raw(hit) })
        .ok_or(BackendError::Unavailable)
}

fn window_point(bounds: CGRect, (x, y): (u16, u16)) -> Option<CGPoint> {
    (x <= 1000 && y <= 1000).then(|| {
        CGPoint::new(
            bounds.origin.x + (bounds.size.width - 1.0) * f64::from(x) / 1000.0,
            bounds.origin.y + (bounds.size.height - 1.0) * f64::from(y) / 1000.0,
        )
    })
}

#[derive(Clone)]
struct WindowTarget {
    element: CFRetained<AXUIElement>,
    bounds: CGRect,
}

impl WindowTarget {
    fn new(element: CFRetained<AXUIElement>) -> Option<Self> {
        let bounds = rect_for(&element)?;
        Some(Self { element, bounds })
    }

    fn same_element(&self, element: &AXUIElement) -> bool {
        CFEqual(Some(&self.element), Some(element))
    }

    fn matches(&self, other: &Self) -> bool {
        self.bounds == other.bounds && self.same_element(&other.element)
    }

    fn validate_planned_window(&self, current: &Self) -> Result<(), BackendError> {
        self.matches(current)
            .then_some(())
            .ok_or(BackendError::StaleElement)
    }

    fn contains_hit(&self, element: &AXUIElement) -> bool {
        self.same_element(element)
            || copy_attribute(element, "AXWindow")
                .ok()
                .and_then(|window| window.downcast::<AXUIElement>().ok())
                .is_some_and(|window| self.same_element(&window))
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
    window_batch: CFRetained<CFArray<CFString>>,
    focused_window_attribute: CFRetained<CFString>,
    value_attribute: CFRetained<CFString>,
    observed_window: Option<WindowTarget>,
    planned_window: Option<WindowTarget>,
}

impl MacBackend {
    pub fn attach_frontmost() -> Result<Self, AttachError> {
        Self::attach(frontmost_pid().ok_or(AttachError::NoFocusedApplication)?)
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
        let _ = Self::set_bool(&application, "AXManualAccessibility", true);
        let mut names: Vec<CFRetained<CFString>> = attribute::BATCH
            .iter()
            .map(|attribute| name(attribute))
            .collect();
        let batch = CFArray::from_retained_objects(&names);
        names.extend([name("AXPosition"), name("AXSize")]);
        Ok(Self {
            application,
            pid,
            image_name,
            registry: HandleRegistry::default(),
            live: HashMap::new(),
            passwords: HashMap::new(),
            batch,
            window_batch: CFArray::from_retained_objects(&names),
            focused_window_attribute: name(attribute::FOCUSED_WINDOW),
            value_attribute: name(attribute::VALUE),
            observed_window: None,
            planned_window: None,
        })
    }

    pub fn image_name(&self) -> &str {
        &self.image_name
    }

    pub fn pid(&self) -> libc::pid_t {
        self.pid
    }

    fn focused_window(&self) -> Option<CFRetained<AXUIElement>> {
        copy_named_attribute(&self.application, &self.focused_window_attribute)
            .ok()?
            .downcast::<AXUIElement>()
            .ok()
    }

    pub fn focused_window_title(&self) -> Option<String> {
        let window = self.focused_window()?;
        copy_attribute(&window, attribute::TITLE)
            .ok()
            .and_then(|value| as_string(&value))
    }

    pub fn window_titles(&self) -> Vec<String> {
        copy_attribute(&self.application, "AXWindows")
            .ok()
            .map(|value| as_elements(&value))
            .into_iter()
            .flatten()
            .filter_map(|window| {
                copy_attribute(&window, attribute::TITLE)
                    .ok()
                    .and_then(|value| as_string(&value))
            })
            .collect()
    }

    pub fn watch_matches(&mut self, folded: &str) -> bool {
        let matches = |text: &str| text.to_lowercase().contains(folded);
        self.snapshot().is_ok_and(|snapshot| {
            !snapshot.elements.is_empty()
                && !snapshot.elements.iter().any(|element| element.is_password)
                && (self.window_titles().iter().any(|title| matches(title))
                    || snapshot.elements.iter().any(|element| {
                        matches(&element.name) || element.value.as_deref().is_some_and(matches)
                    }))
        })
    }

    pub(crate) fn capture_bounds(&self) -> Option<CGRect> {
        self.foreground_window().map(|window| window.bounds)
    }

    fn foreground_window(&self) -> Option<WindowTarget> {
        if !self.alive() || frontmost_pid() != Some(self.pid) {
            return None;
        }
        self.focused_window().and_then(WindowTarget::new)
    }

    pub fn element_bounds(&self, handle: &ElementHandle) -> Option<CGRect> {
        rect_for(self.element(handle).ok()?)
    }

    pub(crate) fn alive(&self) -> bool {
        process_name(self.pid).as_deref() == Some(self.image_name.as_str())
    }

    fn restore_foreground(&self) -> Result<(), BackendError> {
        if !self.alive() {
            return Err(BackendError::Unavailable);
        }
        if frontmost_pid() == Some(self.pid) {
            return Ok(());
        }
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(self.pid)
            .ok_or(BackendError::Unavailable)?;
        if !app.activateWithOptions(NSApplicationActivationOptions::empty()) {
            return Err(BackendError::Unavailable);
        }
        self.wait_for_foreground(Duration::from_millis(500))
            .then_some(())
            .ok_or(BackendError::Unavailable)
    }

    fn wait_for_foreground(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while frontmost_pid() != Some(self.pid) {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    fn activate_switch_target(&self) -> Result<(), BackendError> {
        if !self.alive() {
            return Err(BackendError::Unavailable);
        }
        if frontmost_pid() == Some(self.pid)
            || (Self::set_bool(&self.application, "AXFrontmost", true).is_ok()
                && self.wait_for_foreground(Duration::from_millis(50)))
        {
            return Ok(());
        }
        self.restore_foreground()
    }

    fn switch_application(&mut self, image_name: &str) -> Result<(), BackendError> {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        let mut matches = apps.to_vec().into_iter().filter_map(|app| {
            let pid = app.processIdentifier();
            (app.activationPolicy() == NSApplicationActivationPolicy::Regular
                && process_name(pid).is_some_and(|name| name.eq_ignore_ascii_case(image_name)))
            .then_some(pid)
        });
        let pid = matches.next().ok_or(BackendError::Unavailable)?;
        if matches.next().is_some() {
            return Err(BackendError::Unavailable);
        }
        if pid == self.pid {
            return self.restore_foreground();
        }
        let mut next = Self::attach(pid).map_err(|_| BackendError::Unavailable)?;
        next.activate_switch_target()?;
        next.registry = std::mem::take(&mut self.registry);
        next.registry.retain(&next.live);
        next.planned_window = self.planned_window.take();
        *self = next;
        Ok(())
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
        if frontmost_pid() != Some(self.pid) {
            return Err(BackendError::Unavailable);
        }
        match copy_attribute(&self.application, "AXFocusedUIElement") {
            Ok(focused)
                if focused
                    .downcast_ref::<AXUIElement>()
                    .is_some_and(|item| !is_sensitive(item)) => {}
            Err(error::NO_VALUE | error::ATTRIBUTE_UNSUPPORTED)
                if !self.passwords.values().any(|v| *v) => {}
            _ => return Err(BackendError::Unsupported),
        }
        let key = mapping::virtual_key(chord.key).ok_or(BackendError::Unsupported)?;
        let flags = CGEventFlags(mapping::event_flags(chord));
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, key, down).ok_or(BackendError::Failed)?;
            CGEvent::set_flags(Some(&event), flags);
            CGEvent::post_to_pid(self.pid, Some(&event));
        }
        Ok(())
    }

    fn mouse(
        &self,
        from: (u16, u16),
        to: Option<(u16, u16)>,
        expected: Option<&WindowTarget>,
    ) -> Result<(), BackendError> {
        if !CGPreflightPostEventAccess() {
            return Err(BackendError::Unavailable);
        }
        let window = self.foreground_window().ok_or(BackendError::Unavailable)?;
        if let Some(expected) = expected {
            expected.validate_planned_window(&window)?;
        }
        let validate_hit = |point| {
            let hit = hit_at(point)?;
            let mut pid = 0;
            checked(unsafe { hit.pid(NonNull::from(&mut pid)) })?;
            if pid != self.pid || is_sensitive(&hit) || !window.contains_hit(&hit) {
                return Err(BackendError::Unsupported);
            }
            Ok(())
        };
        let from = window_point(window.bounds, from).ok_or(BackendError::Unsupported)?;
        let end = match to {
            Some(to) => window_point(window.bounds, to).ok_or(BackendError::Unsupported)?,
            None => from,
        };
        validate_hit(from)?;
        let mut sequence = vec![
            (CGEventType::MouseMoved, from),
            (CGEventType::LeftMouseDown, from),
        ];
        if to.is_some() {
            validate_hit(end)?;
            sequence.push((CGEventType::LeftMouseDragged, end));
        }
        sequence.push((CGEventType::LeftMouseUp, end));
        let events = sequence
            .into_iter()
            .map(|(kind, point)| {
                let event = CGEvent::new_mouse_event(None, kind, point, CGMouseButton::Left)
                    .ok_or(BackendError::Failed)?;
                if kind != CGEventType::MouseMoved {
                    CGEvent::set_integer_value_field(
                        Some(&event),
                        CGEventField::MouseEventClickState,
                        1,
                    );
                }
                Ok(event)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut events = events.iter();
        CGEvent::post(CGEventTapLocation::HIDEventTap, events.next().map(|e| &**e));
        std::thread::sleep(MOUSE_EVENT_INTERVAL);
        if !self
            .foreground_window()
            .is_some_and(|current| window.matches(&current))
        {
            return Err(BackendError::Unavailable);
        }
        validate_hit(from)?;
        if to.is_some() {
            validate_hit(end)?;
        }
        let mut events = events.peekable();
        while let Some(event) = events.next() {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
            if events.peek().is_some() {
                std::thread::sleep(if to.is_some() {
                    MOUSE_DRAG_INTERVAL
                } else {
                    MOUSE_EVENT_INTERVAL
                });
            }
        }
        Ok(())
    }
}

impl Backend for MacBackend {
    fn foreground_application(&self) -> Option<String> {
        frontmost_pid().and_then(process_name)
    }

    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        if !self.alive() {
            return Err(BackendError::Unavailable);
        }
        let window = self.focused_window();
        self.observed_window = None;
        let has_window = window.is_some();
        let root = window.unwrap_or_else(|| self.application.clone());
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
            let is_window = depth == 0 && has_window;
            let names = if is_window {
                &self.window_batch
            } else {
                &self.batch
            };
            let Ok(attributes) = read_batch(&element, names.as_opaque()) else {
                continue;
            };
            if is_window {
                self.observed_window = attributes.bounds.map(|bounds| WindowTarget {
                    element: element.clone(),
                    bounds,
                });
            }
            let role = attributes.role.unwrap_or_default();
            let subrole = attributes.subrole.as_deref();
            let password = is_secure_text(&role, subrole);
            let sensitive = is_sensitive_field(
                &role,
                subrole,
                [
                    attributes.title.as_deref(),
                    attributes.description.as_deref(),
                ]
                .into_iter()
                .flatten(),
            );
            let value = (!sensitive && mapping::holds_value(&role))
                .then(|| copy_named_attribute(&element, &self.value_attribute).ok())
                .flatten();
            let text_value = value.as_deref().and_then(as_string);
            let payment_text = is_read_only_label(&role)
                && text_value
                    .as_deref()
                    .is_some_and(|text| is_payment_card_field(sensitivity_role(&role), text));
            let sensitive = sensitive || payment_text;
            let number = value
                .as_deref()
                .and_then(|value| value.downcast_ref::<CFNumber>())
                .and_then(CFNumber::as_i64);
            let handle = self.registry.assign(&element);
            let id = HandleRegistry::<CFRetained<AXUIElement>>::id(&handle).unwrap_or(0);
            let label = attributes
                .title
                .filter(|title| !title.is_empty())
                .or(attributes.description)
                .unwrap_or_default();
            elements.push(RawElement {
                handle,
                depth,
                role: mapping::role_for(&role),
                name: if password || (is_read_only_label(&role) && sensitive) {
                    String::new()
                } else {
                    label
                },
                value: snapshot_text_value(&role, sensitive, text_value),
                is_password: sensitive,
                states: ElementStates {
                    enabled: attributes.enabled.unwrap_or(true),
                    focused: attributes.focused.unwrap_or(false),
                    checked: mapping::checked_from_value(&role, number),
                    expanded: attributes.expanded,
                    selected: attributes.selected,
                },
                capabilities: mapping::capabilities(
                    &role,
                    sensitive,
                    attributes.selected.is_some(),
                    attributes.expanded.is_some(),
                ),
                bounds: Bounds::default(),
                automation_id: attributes.identifier,
            });
            passwords.insert(id, sensitive);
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

    fn begin_plan(&mut self) {
        self.planned_window.clone_from(&self.observed_window);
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
        match command {
            Command::ClickPoint { x, y } => return self.mouse((*x, *y), None, None),
            Command::SwitchApp(app) => return self.switch_application(app),
            Command::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
            } => {
                return self.mouse((*from_x, *from_y), Some((*to_x, *to_y)), None);
            }
            _ => {}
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
                if self.passwords.get(&id).copied().unwrap_or(true) || is_sensitive(element) {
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
            | Command::SwitchApp(_)
            | Command::TypeText(_) => Err(BackendError::Unsupported),
        }
    }

    fn perform_confirmed(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        match command {
            Command::ClickPoint { x, y } => {
                let window = self
                    .planned_window
                    .as_ref()
                    .ok_or(BackendError::Unavailable)?;
                self.restore_foreground()?;
                self.mouse((*x, *y), None, Some(window))
            }
            Command::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
            } => {
                let window = self
                    .planned_window
                    .as_ref()
                    .ok_or(BackendError::Unavailable)?;
                self.restore_foreground()?;
                self.mouse((*from_x, *from_y), Some((*to_x, *to_y)), Some(window))
            }
            Command::Key(_) => {
                self.restore_foreground()?;
                self.perform(target, command)
            }
            _ => self.perform(target, command),
        }
    }

    fn capture_png_data_url(&mut self) -> Option<String> {
        crate::capture::capture_window(self, Some(768), None)
            .ok()
            .map(|frame| frame.to_data_url())
    }

    fn input_risk(&self, command: &Command) -> Risk {
        if matches!(command, Command::ClickPoint { .. } | Command::Drag { .. }) {
            Risk::External
        } else {
            Risk::None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[track_caller]
    fn wait_for<T>(mut read: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(value) = read() {
                return value;
            }
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "fixture timed out"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    fn open_fixture(app: &str, argument: Option<&str>) {
        assert!(
            std::process::Command::new("/usr/bin/open")
                .args(["-a", app])
                .args(argument)
                .status()
                .unwrap()
                .success()
        );
    }

    fn attached_fixture(image: &str) -> MacBackend {
        wait_for(|| {
            MacBackend::attach_frontmost()
                .ok()
                .filter(|backend| backend.image_name().eq_ignore_ascii_case(image))
        })
    }

    fn chrome_fixture(html: &str) -> MacBackend {
        use std::fmt::Write;

        let mut url = "data:text/html,".to_owned();
        for byte in html.bytes() {
            write!(url, "%{byte:02X}").unwrap();
        }
        open_fixture("Google Chrome", Some(&url));
        let backend = attached_fixture("google chrome");
        let _ = MacBackend::set_bool(&backend.application, "AXEnhancedUserInterface", true);
        backend
    }

    #[test]
    fn static_snapshot_text_does_not_bypass_sensitive_filtering() {
        assert_eq!(
            snapshot_text_value("AXStaticText", false, Some("ready".to_owned())),
            Some("ready".to_owned())
        );
        assert_eq!(
            snapshot_text_value("AXStaticText", true, Some("withheld".to_owned())),
            None
        );
    }

    #[test]
    fn ax_roles_distinguish_value_inputs_from_buttons_and_plain_text() {
        let label = "License expiration date";
        let sensitive = is_sensitive_field("AXStaticText", None, [label]);
        assert!(!sensitive);
        assert_eq!(
            snapshot_text_value("AXStaticText", sensitive, Some(label.to_owned())).as_deref(),
            Some(label)
        );
        assert!(!is_sensitive_field("AXHeading", None, [label]));
        for role in [
            "AXTextField",
            "AXTextArea",
            "AXComboBox",
            "AXPopUpButton",
            "AXRadioGroup",
            "AXIncrementor",
            "AXSlider",
        ] {
            assert!(is_sensitive_field(role, None, ["Expiration date"]));
            assert!(is_sensitive_field(role, None, ["CVC2"]));
            assert!(is_sensitive_field(role, None, ["Card expiration date"]));
            assert!(is_sensitive_field(role, None, ["Account PIN"]));
        }
        for (role, label) in [
            ("AXWindow", "SD Card"),
            ("AXButton", "Add card"),
            ("AXButton", "Pin message"),
            ("AXMenuItem", "Pin message"),
            ("AXMenuButton", "Pin message"),
            ("AXLink", "Reset password"),
        ] {
            assert!(!is_sensitive_field(role, None, [label]), "{role}: {label}");
        }
        assert!(is_sensitive_field(
            "AXTextField",
            Some("AXSecureTextField"),
            []
        ));
        assert!(is_sensitive_field("AXSecureTextField", None, []));
        assert!(is_sensitive_field("AXStaticText", None, ["Visa •••• 4242"]));
    }

    #[test]
    #[ignore = "requires local GUI, Google Chrome, and Accessibility permission"]
    fn observes_chrome_static_text_value() {
        let start = Instant::now();
        let mut backend =
            chrome_fixture("<title>Compuse static text fixture</title><p>Job output is ready</p>");
        wait_for(|| {
            backend
                .snapshot()
                .ok()?
                .elements
                .iter()
                .any(|el| {
                    el.role == compuse_agent::Role::Text
                        && el.name.is_empty()
                        && el.value.as_deref() == Some("Job output is ready")
                })
                .then_some(())
        });
        println!(
            "Static AX value observed_ms: {:.2}",
            start.elapsed().as_secs_f64() * 1000.
        );
    }

    #[test]
    #[ignore = "requires local GUI, Chrome, Accessibility and Screen Recording permission"]
    fn visual_capture_allows_a_read_only_expiration_label() {
        let label = "License expiration date";
        let mut backend = chrome_fixture(
            "<title>Compuse visual fixture</title><p aria-label='License expiration date'>License expiration date</p>",
        );
        wait_for(|| {
            backend
                .snapshot()
                .ok()?
                .elements
                .iter()
                .any(|element| {
                    !element.is_password
                        && (element.name == label || element.value.as_deref() == Some(label))
                })
                .then_some(())
        });
        crate::capture::capture_window(&mut backend, Some(400), None).unwrap();
        assert!(backend.watch_matches("license expiration date"));
    }

    #[test]
    #[ignore = "requires local GUI, Google Chrome, and Accessibility permission"]
    fn visual_capture_and_watch_refuse_a_static_card_summary() {
        let mut backend = chrome_fixture(
            "<title>Compuse visual fixture</title><p>Card number 4111 1111 1111 1111</p><p>Visa •••• 4242</p>",
        );
        wait_for(|| {
            backend
                .snapshot()
                .ok()?
                .elements
                .iter()
                .any(|element| element.role == compuse_agent::Role::Text && element.is_password)
                .then_some(())
        });
        assert!(!backend.watch_matches("4111"));
        assert!(!backend.watch_matches("4242"));
        assert!(!backend.watch_matches("compuse visual fixture"));
        assert_eq!(
            crate::capture::capture_window(&mut backend, Some(400), None)
                .err()
                .map(|error| error.kind()),
            Some(std::io::ErrorKind::PermissionDenied)
        );
    }

    #[test]
    #[ignore = "requires local GUI, Google Chrome, and Accessibility permission"]
    fn visual_capture_refuses_a_payment_only_window() {
        let mut backend = chrome_fixture(
            r#"<title>Compuse visual fixture</title><input aria-label="Fixture card number">"#,
        );
        wait_for(|| {
            let snapshot = backend.snapshot().ok()?;
            snapshot
                .elements
                .iter()
                .any(|el| el.name == "Fixture card number")
                .then_some(())
        });
        assert_eq!(
            crate::capture::capture_window(&mut backend, Some(400), None)
                .err()
                .map(|error| error.kind()),
            Some(std::io::ErrorKind::PermissionDenied)
        );
    }

    #[test]
    #[ignore = "requires local GUI, Google Chrome, and Accessibility and Screen Recording permission"]
    fn visual_capture_checks_input_roles_not_window_or_button_labels() {
        let mut safe = chrome_fixture(
            r#"<title>SD Card</title><button>Add card</button><button>Pin message</button><input aria-label="License expiration date" value="fixture license date"><input aria-label="Membership Card No." value="fixture member identifier"><input aria-label="Date (DD/MM/YYYY)" value="fixture generic date"><input aria-label="Billing Address Line 1" value="fixture address line"><input aria-label="Billing Date (M/D/Y)" value="fixture billing date">"#,
        );
        wait_for(|| safe.watch_matches("pin message").then_some(()));
        assert!(safe.watch_matches("sd card"));
        assert!(safe.watch_matches("fixture license date"));
        assert!(safe.watch_matches("fixture member identifier"));
        assert!(safe.watch_matches("fixture generic date"));
        assert!(safe.watch_matches("fixture address line"));
        assert!(safe.watch_matches("fixture billing date"));
        crate::capture::capture_window(&mut safe, Some(400), None).unwrap();

        for label in [
            "Expiration date",
            "Expiration date (MM/YYYY)",
            "Exp. MM/YY",
            "Exp. M/YY",
            "Exp. M/D/Y",
            "Valid Until (DD/MM/YYYY)",
            "Card Month",
            "MM/YY",
            "MM/YYYY",
            "MM / YY",
            "CVC2",
            "Card No.",
            "Card #",
        ] {
            let mut backend = chrome_fixture(&format!(
                r#"<title>Compuse visual fixture</title><input aria-label="{label}" value="fixture value">"#
            ));
            let field = wait_for(|| {
                backend
                    .snapshot()
                    .ok()?
                    .elements
                    .into_iter()
                    .find(|element| element.role == Role::Edit && element.name == label)
            });
            assert!(field.is_password);
            assert!(field.value.is_none());
            assert!(!backend.watch_matches("fixture value"));
            assert_eq!(
                crate::capture::capture_window(&mut backend, Some(400), None)
                    .err()
                    .map(|error| error.kind()),
                Some(std::io::ErrorKind::PermissionDenied)
            );
        }
    }

    #[test]
    #[ignore = "requires local Finder and Accessibility permission"]
    fn finder_observe_latency_probe() {
        open_fixture("Finder", Some("/Applications"));
        let mut backend = attached_fixture("finder");
        let reference = wait_for(|| {
            let snapshot = backend.snapshot().ok()?;
            (snapshot.elements.len() > 5).then_some(snapshot)
        });
        let shape = |snapshot: &RawSnapshot| {
            snapshot
                .elements
                .iter()
                .map(|element| {
                    (
                        element.depth,
                        element.role,
                        element.is_password,
                        element.value.is_some(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let expected = shape(&reference);
        let mut times = Vec::new();
        for _ in 0..120 {
            let start = Instant::now();
            let snapshot = backend.snapshot().unwrap();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(shape(&snapshot), expected);
            assert_eq!(frontmost_pid(), Some(backend.pid()));
        }
        times.sort_by(f64::total_cmp);
        println!(
            "Finder nodes={} observe p50={:.2} p95={:.2} n={}",
            expected.len(),
            times[59],
            times[113],
            times.len()
        );
    }

    #[test]
    #[ignore = "requires local GUI, Accessibility permission, and Visual Studio Code"]
    fn vscode_observe_latency_probe() {
        open_fixture("Visual Studio Code", None);
        let mut backend = attached_fixture("code");
        let reference = wait_for(|| {
            let snapshot = backend.snapshot().ok()?;
            (snapshot.elements.iter().any(|el| el.role == Role::Document)).then_some(snapshot)
        });
        let actionable = |snapshot: &RawSnapshot| {
            snapshot
                .elements
                .iter()
                .filter(|el| !el.capabilities.is_empty())
                .cloned()
                .collect::<Vec<_>>()
        };
        let expected = actionable(&reference);
        assert!(!expected.is_empty());
        let mut times = Vec::new();
        for _ in 0..20 {
            let start = Instant::now();
            let snapshot = backend.snapshot().unwrap();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(frontmost_pid(), Some(backend.pid()));
            assert_eq!(snapshot.elements.len(), reference.elements.len());
            assert!(
                actionable(&snapshot) == expected,
                "actionable AX elements changed"
            );
        }
        times.sort_by(f64::total_cmp);
        let max_depth = reference.elements.iter().map(|el| el.depth).max().unwrap();
        let actionable_depth = expected.iter().map(|el| el.depth).max().unwrap();
        let beyond_8 = expected.iter().filter(|el| el.depth > 8).count();
        println!(
            "VS Code observe_ms p50={:.2} p95={:.2} n={} nodes={} actionable={} max_depth={max_depth} actionable_depth={actionable_depth} actionable_beyond_depth_8={beyond_8}",
            times[9],
            times[18],
            times.len(),
            reference.elements.len(),
            expected.len()
        );
    }

    #[test]
    #[ignore = "requires local GUI, Accessibility permission, and Visual Studio Code"]
    fn native_and_electron_observe_and_switch() {
        let mut finder_snapshot = None;
        for (app, image, argument) in [
            ("Calculator", "calculator", None),
            ("Finder", "finder", Some("/Applications")),
            ("TextEdit", "textedit", None),
            ("Visual Studio Code", "code", None),
        ] {
            open_fixture(app, argument);
            let mut backend = attached_fixture(image);
            wait_for(|| {
                let snapshot = backend.snapshot().ok()?;
                (snapshot.elements.len() > 5
                    && (app != "Visual Studio Code"
                        || snapshot
                            .elements
                            .iter()
                            .any(|el| el.role == compuse_agent::Role::Document)))
                .then_some(())
            });
            let mut times = Vec::new();
            for _ in 0..20 {
                let start = Instant::now();
                let snapshot = backend.snapshot().unwrap();
                times.push(start.elapsed().as_secs_f64() * 1000.0);
                assert!(snapshot.elements.len() > 5);
                if app == "Finder" {
                    finder_snapshot = Some(snapshot);
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{app} observe_ms: p50={:.2} p95={:.2} n={}",
                times[9],
                times[18],
                times.len()
            );
            if app == "Visual Studio Code" {
                let original = backend.snapshot().unwrap();
                assert_eq!(backend.foreground_application().as_deref(), Some("code"));
                let start = Instant::now();
                backend
                    .perform(None, &Command::SwitchApp("finder".to_owned()))
                    .unwrap();
                let act_ms = start.elapsed().as_secs_f64() * 1000.0;
                let switched = backend.snapshot().unwrap();
                assert_eq!(frontmost_pid(), Some(backend.pid()));
                assert_eq!(backend.foreground_application().as_deref(), Some("finder"));
                assert_eq!(
                    switched.application,
                    finder_snapshot.as_ref().unwrap().application
                );
                assert!(backend.element(&original.elements[0].handle).is_err());
                println!(
                    "SwitchApp act_ms: {act_ms:.2}; foreground and AX total_ms: {:.2}",
                    start.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
    }

    #[test]
    #[ignore = "requires local GUI, Google Chrome, and Accessibility permission"]
    fn chrome_fixture_edit_toggle_drag_and_sensitive_refusal() {
        let html = r#"<html><title>Compuse AX fixture</title><style>
input[type=range] { appearance:none;display:block;width:360px;height:20px;margin:40px;background:#ddd }
input[type=range]::-webkit-slider-thumb { appearance:none;width:20px;height:20px;background:#2675bf }
</style><input aria-label="Fixture edit" value="before"><input type="checkbox" aria-label="Fixture toggle"><input type="password" aria-label="Fixture protected"><input aria-label="Fixture card number"><button id="pad" aria-label="Fixture drag pad" style="display:block;width:360px;height:80px;margin:40px">Drag pad</button><input id="result" aria-label="Fixture result" value="waiting" readonly><input type="range" id="slider" aria-label="Fixture range" value="20"><input id="rangeResult" aria-label="Fixture range result" value="20" readonly><script>
const pad = document.getElementById('pad');
let start;
let moved = false;
pad.onpointerdown = e => { start = e.clientX; moved = false; pad.setPointerCapture(e.pointerId); };
pad.onpointermove = e => { if (e.isTrusted && e.buttons === 1 && e.clientX - start > 100) moved = true; };
pad.onpointerup = e => { if (e.isTrusted && moved) document.getElementById('result').value = 'dragged'; };
const slider = document.getElementById('slider');
slider.oninput = e => { if (e.isTrusted) document.getElementById('rangeResult').value = slider.value; };
</script></html>"#;
        let mut backend = chrome_fixture(html);
        let find = |backend: &mut MacBackend, name: &str| {
            let element = || {
                backend
                    .snapshot()
                    .ok()?
                    .elements
                    .into_iter()
                    .find(|el| el.name == name)
            };
            wait_for(element)
        };
        let edit = find(&mut backend, "Fixture edit");
        let focus = Instant::now();
        backend
            .perform(Some(&edit.handle), &Command::Focus)
            .unwrap();
        wait_for(|| {
            find(&mut backend, "Fixture edit")
                .states
                .focused
                .then_some(())
        });
        println!(
            "Focus AX verified_ms: {:.2}",
            focus.elapsed().as_secs_f64() * 1000.0
        );
        let set = Instant::now();
        backend
            .perform(Some(&edit.handle), &Command::SetValue("after".to_owned()))
            .unwrap();
        wait_for(|| {
            (find(&mut backend, "Fixture edit").value.as_deref() == Some("after")).then_some(())
        });
        println!(
            "SetValue AX verified_ms: {:.2}",
            set.elapsed().as_secs_f64() * 1000.0
        );
        let toggle = find(&mut backend, "Fixture toggle");
        let start = Instant::now();
        assert_eq!(toggle.states.checked, Some(false));
        backend
            .perform(Some(&toggle.handle), &Command::Toggle)
            .unwrap();
        wait_for(|| {
            (find(&mut backend, "Fixture toggle").states.checked == Some(true)).then_some(())
        });
        println!(
            "Toggle AX verified_ms: {:.2}",
            start.elapsed().as_secs_f64() * 1000.0
        );
        let protected = wait_for(|| {
            backend
                .snapshot()
                .ok()?
                .elements
                .into_iter()
                .find(|el| el.is_password && el.name.is_empty())
        });
        assert!(protected.value.is_none());
        let payment = find(&mut backend, "Fixture card number");
        assert!(payment.is_password);
        assert!(payment.value.is_none());
        for field in [protected, payment] {
            assert_eq!(
                backend.perform(Some(&field.handle), &Command::SetValue(String::new())),
                Err(BackendError::Unsupported)
            );
        }
        println!("Protected fields withheld and writes refused");
        let pad = find(&mut backend, "Fixture drag pad");
        assert_eq!(
            find(&mut backend, "Fixture result").value.as_deref(),
            Some("waiting")
        );
        let drag = |backend: &mut MacBackend, element: &ElementHandle, from: f64, to: f64| {
            let window = backend.capture_bounds().unwrap();
            let frame = backend.element_bounds(element).unwrap();
            let x = |fraction: f64| {
                (((frame.origin.x + fraction * frame.size.width - window.origin.x) * 1000.0)
                    / (window.size.width - 1.0_f64))
                    .round() as u16
            };
            let y = (((frame.origin.y + frame.size.height / 2.0 - window.origin.y) * 1000.0)
                / (window.size.height - 1.0))
                .round() as u16;
            let start = Instant::now();
            backend.begin_plan();
            backend
                .perform_confirmed(
                    None,
                    &Command::Drag {
                        from_x: x(from),
                        from_y: y,
                        to_x: x(to),
                        to_y: y,
                    },
                )
                .unwrap();
            (start, start.elapsed().as_secs_f64() * 1000.0)
        };
        let (start, act_ms) = drag(&mut backend, &pad.handle, 0.2, 0.8);
        wait_for(|| {
            (find(&mut backend, "Fixture result").value.as_deref() == Some("dragged")).then_some(())
        });
        println!(
            "Drag act_ms: {act_ms:.2}; drag plus verification_ms: {:.2}",
            start.elapsed().as_secs_f64() * 1000.0
        );
        let range = find(&mut backend, "Fixture range");
        let (start, act_ms) = drag(&mut backend, &range.handle, 78.0 / 360.0, 282.0 / 360.0);
        let result = wait_for(|| {
            let result = find(&mut backend, "Fixture range result")
                .value?
                .parse::<u32>()
                .ok()?;
            (result >= 75).then_some(result)
        });
        println!(
            "HTML range 20 -> {result}, act_ms: {act_ms:.2}; drag plus verification_ms: {:.2}",
            start.elapsed().as_secs_f64() * 1000.0
        );
    }

    #[test]
    fn window_target_requires_both_identity_and_frame() {
        let bounds = CGRect::new(CGPoint::new(10.0, 20.0), CGSize::new(400.0, 300.0));
        let element = unsafe { AXUIElement::new_application(100) };
        let planned = WindowTarget { element, bounds };
        let same = WindowTarget {
            element: unsafe { AXUIElement::new_application(100) },
            bounds,
        };
        assert!(planned.matches(&same));
        assert_eq!(planned.validate_planned_window(&same), Ok(()));
        let moved = WindowTarget {
            element: same.element,
            bounds: CGRect::new(CGPoint::new(11.0, 20.0), bounds.size),
        };
        assert!(!planned.matches(&moved));
        assert_eq!(
            planned.validate_planned_window(&moved),
            Err(BackendError::StaleElement)
        );
        let other = WindowTarget {
            element: unsafe { AXUIElement::new_application(101) },
            bounds,
        };
        assert!(!planned.matches(&other));
        assert_eq!(
            planned.validate_planned_window(&other),
            Err(BackendError::StaleElement)
        );
        assert!(!planned.contains_hit(&other.element));
    }

    #[test]
    fn window_points_keep_negative_display_origins_and_reject_invalid_coordinates() {
        let bounds = CGRect::new(CGPoint::new(-2000.0, -400.0), CGSize::new(1201.0, 801.0));
        assert_eq!(window_point(bounds, (0, 0)), Some(bounds.origin));
        assert_eq!(
            window_point(bounds, (500, 500)),
            Some(CGPoint::new(-1400.0, 0.0))
        );
        assert_eq!(
            window_point(bounds, (1000, 1000)),
            Some(CGPoint::new(-800.0, 400.0))
        );
        assert_eq!(window_point(bounds, (0, 1001)), None);
    }

    fn calculator() -> MacBackend {
        let path = std::env::current_exe().unwrap();
        assert!(
            unsafe { AXIsProcessTrusted() },
            "AX trust missing for {}",
            path.display()
        );
        assert!(
            CGPreflightPostEventAccess(),
            "Quartz post access missing for {}",
            path.display()
        );
        let backend = MacBackend::attach_frontmost().expect("focus Calculator before running");
        assert!(backend.image_name().eq_ignore_ascii_case("calculator"));
        println!(
            "AX and Quartz post access granted for {}; Calculator frontmost",
            path.display()
        );
        backend
    }

    fn value(backend: &MacBackend, display: &ElementHandle) -> String {
        let display = backend.element(display).unwrap();
        copy_attribute(display, attribute::VALUE)
            .as_deref()
            .ok()
            .and_then(as_string)
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_digit)
            .collect()
    }

    fn observe_digit(backend: &MacBackend, display: &ElementHandle, expected: &str) -> Duration {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if value(backend, display) == expected {
                return start.elapsed();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("Calculator did not reflect the expected fixture state {expected}");
    }

    #[test]
    #[ignore = "requires a focused Calculator in Basic mode and Accessibility permission"]
    fn calculator_snapshot_ax_press_keyboard_and_mouse() {
        let mut backend = calculator();
        let mut times = vec![];
        for _ in 0..20 {
            let start = Instant::now();
            let snapshot = backend.snapshot().unwrap();
            assert!(snapshot.elements.len() > 20);
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        println!(
            "Calculator AX observe_ms: p50={:.2} p95={:.2} n={}",
            times[9],
            times[18],
            times.len()
        );
        let snapshot = backend.snapshot().unwrap();
        let by_id = |id| {
            snapshot
                .elements
                .iter()
                .find(|el| el.automation_id.as_deref() == Some(id))
                .unwrap()
        };
        let display = snapshot
            .elements
            .iter()
            .find(|el| {
                el.role == compuse_agent::Role::Text && !value(&backend, &el.handle).is_empty()
            })
            .unwrap()
            .handle
            .clone();
        let clear = snapshot
            .elements
            .iter()
            .find(|el| matches!(el.automation_id.as_deref(), Some("AllClear" | "Clear")))
            .unwrap()
            .handle
            .clone();
        let seven = by_id("Seven").handle.clone();
        let five = by_id("Five").handle.clone();
        backend.perform(Some(&clear), &Command::Invoke).unwrap();
        observe_digit(&backend, &display, "0");
        let start = Instant::now();
        backend.perform(Some(&seven), &Command::Invoke).unwrap();
        let ax_ms = start.elapsed().as_secs_f64() * 1000.0;
        observe_digit(&backend, &display, "7");
        let start = Instant::now();
        backend
            .perform(None, &Command::Key(KeyChord::parse("3").unwrap()))
            .unwrap();
        let key_ms = start.elapsed().as_secs_f64() * 1000.0;
        observe_digit(&backend, &display, "73");
        let win = backend.capture_bounds().unwrap();
        assert_eq!(backend.observed_window.as_ref().unwrap().bounds, win);
        let target = backend.element_bounds(&five).unwrap();
        let x = ((target.origin.x + target.size.width / 2.0 - win.origin.x) * 1000.0
            / (win.size.width - 1.0))
            .round() as u16;
        let y = ((target.origin.y + target.size.height / 2.0 - win.origin.y) * 1000.0
            / (win.size.height - 1.0))
            .round() as u16;
        let point = window_point(win, (x, y)).unwrap();
        let hit = hit_at(point).unwrap();
        let id = copy_attribute(&hit, attribute::IDENTIFIER)
            .ok()
            .and_then(|id| as_string(&id));
        let event =
            CGEvent::new_mouse_event(None, CGEventType::LeftMouseDown, point, CGMouseButton::Left)
                .unwrap();
        println!(
            "Calculator window {win:?}; Five frame {target:?}; Quartz point {:?}; AX hit {id:?}",
            CGEvent::location(Some(&event))
        );
        assert_eq!(CGEvent::location(Some(&event)), point);
        assert_eq!(id.as_deref(), Some("Five"));
        backend.begin_plan();
        let start = Instant::now();
        backend
            .perform_confirmed(None, &Command::ClickPoint { x, y })
            .unwrap();
        let mouse_ms = start.elapsed().as_secs_f64() * 1000.0;
        observe_digit(&backend, &display, "735");
        backend
            .perform(None, &Command::Key(KeyChord::parse("Escape").unwrap()))
            .unwrap();
        observe_digit(&backend, &display, "0");
        println!(
            "Calculator verified AXPress, key, and click act_ms: {ax_ms:.2}, {key_ms:.2}, {mouse_ms:.2}"
        );
    }

    #[test]
    #[ignore = "requires a focused Calculator and Screen Recording permission"]
    fn calculator_capture_latency_probe() {
        let mut backend = calculator();
        assert!(crate::capture::request_access());
        let reference = crate::capture::capture_window(&mut backend, Some(400), None).unwrap();
        let mut times = Vec::new();
        for _ in 0..40 {
            let start = Instant::now();
            let frame = crate::capture::capture_window(&mut backend, Some(400), None).unwrap();
            times.push(start.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(
                (frame.width, frame.height, frame.dhash),
                (reference.width, reference.height, reference.dhash)
            );
            assert!(frame.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
        times.sort_by(f64::total_cmp);
        println!(
            "Calculator capture_ms: p50={:.2} p95={:.2} verified=40/40",
            (times[19] + times[20]) / 2.0,
            times[37]
        );
    }

    #[test]
    #[ignore = "requires a focused Calculator and Screen Recording permission"]
    fn calculator_capture_png_and_native_crop() {
        let mut backend = calculator();
        assert!(
            crate::capture::request_access(),
            "grant Screen Recording access and rerun"
        );
        let start = Instant::now();
        let frame = crate::capture::capture_window(&mut backend, Some(400), None).unwrap();
        let elapsed = start.elapsed();
        let crop = crate::capture::capture_window(&mut backend, Some(4096), Some((500, 500, 0.28)))
            .unwrap();
        let mapping = crop.crop.unwrap();
        assert_eq!(
            (crop.width, crop.height),
            (mapping.crop_w as usize, mapping.crop_h as usize)
        );
        assert_ne!(frame.dhash, crop.dhash);
        assert!(frame.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(crop.png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        println!(
            "Calculator PNG {}x{} from {}x{}, {} bytes, {:.1} ms; crop {}x{}",
            frame.width,
            frame.height,
            frame.source_width,
            frame.source_height,
            frame.png_bytes.len(),
            elapsed.as_secs_f64() * 1000.0,
            crop.width,
            crop.height
        );
    }
}
