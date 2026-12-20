#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;

use compuse_agent::{
    Backend, BackendError, Bounds, Command, Direction, ElementHandle, ElementStates, KeyChord,
    RawElement, RawSnapshot,
};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_I4, VariantClear,
};
use windows::Win32::UI::Accessibility::{
    AutomationElementMode_Full, CUIAutomation, CUIAutomation8, IUIAutomation,
    IUIAutomationCacheRequest, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationScrollItemPattern, IUIAutomationScrollPattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, IUIAutomationValuePattern,
    ScrollAmount, ScrollAmount_NoAmount, ScrollAmount_SmallDecrement, ScrollAmount_SmallIncrement,
    TreeScope_Subtree, UIA_E_ELEMENTNOTAVAILABLE, UIA_E_ELEMENTNOTENABLED, UIA_E_NOTSUPPORTED,
    UIA_PATTERN_ID, UIA_PROPERTY_ID,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsWindow, SetForegroundWindow};
use windows::core::{BSTR, Interface, PWSTR};

use crate::mapping::{self, PatternAvailability, TraversalLimits, pattern, property};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachError {
    ThreadIsSingleThreadedApartment,
    Com(i32),
    NoWindow,
    ProcessUnavailable,
}

impl fmt::Display for AttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ThreadIsSingleThreadedApartment => formatter.write_str(
                "UI Automation must run on a multithreaded-apartment thread that owns no windows",
            ),
            Self::Com(code) => write!(
                formatter,
                "COM initialization failed with HRESULT {code:#010x}"
            ),
            Self::NoWindow => formatter.write_str("the window handle does not identify a window"),
            Self::ProcessUnavailable => {
                formatter.write_str("the window's process identity could not be read")
            }
        }
    }
}

impl std::error::Error for AttachError {}

struct ComApartment {
    not_send: PhantomData<*const ()>,
}

impl ComApartment {
    fn enter() -> Result<Self, AttachError> {
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result == RPC_E_CHANGED_MODE {
            return Err(AttachError::ThreadIsSingleThreadedApartment);
        }
        result
            .ok()
            .map_err(|error| AttachError::Com(error.code().0))?;
        Ok(Self {
            not_send: PhantomData,
        })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        let _ = self.not_send;
        unsafe { CoUninitialize() };
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct OwnedVariant(VARIANT);

impl Drop for OwnedVariant {
    fn drop(&mut self) {
        let _ = unsafe { VariantClear(&mut self.0) };
    }
}

impl OwnedVariant {
    fn kind(&self) -> VARENUM {
        unsafe { self.0.Anonymous.Anonymous.vt }
    }

    fn as_bool(&self) -> Option<bool> {
        (self.kind() == VT_BOOL)
            .then(|| unsafe { self.0.Anonymous.Anonymous.Anonymous.boolVal.0 != 0 })
    }

    fn as_i32(&self) -> Option<i32> {
        (self.kind() == VT_I4).then(|| unsafe { self.0.Anonymous.Anonymous.Anonymous.lVal })
    }

    fn as_string(&self) -> Option<String> {
        (self.kind() == VT_BSTR).then(|| unsafe {
            String::from_utf16_lossy(&self.0.Anonymous.Anonymous.Anonymous.bstrVal)
        })
    }

    fn as_i32_array(&self) -> Option<Vec<i32>> {
        if self.kind() != VARENUM(VT_ARRAY.0 | VT_I4.0) {
            return None;
        }
        let array: *const SAFEARRAY = unsafe { self.0.Anonymous.Anonymous.Anonymous.parray };
        if array.is_null() || unsafe { SafeArrayGetDim(array) } != 1 {
            return None;
        }
        let lower = unsafe { SafeArrayGetLBound(array, 1) }.ok()?;
        let upper = unsafe { SafeArrayGetUBound(array, 1) }.ok()?;
        (lower..=upper)
            .map(|index| {
                let mut value = 0i32;
                unsafe {
                    SafeArrayGetElement(array, &index, (&mut value as *mut i32).cast::<c_void>())
                }
                .ok()
                .map(|()| value)
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowTarget {
    raw_handle: isize,
    process_id: u32,
    process_created: u64,
    image_name: String,
}

impl WindowTarget {
    pub fn foreground() -> Result<Self, AttachError> {
        let window = unsafe { GetForegroundWindow() };
        Self::from_raw_handle(window.0 as isize)
    }

    pub fn from_raw_handle(raw_handle: isize) -> Result<Self, AttachError> {
        let window = HWND(raw_handle as *mut c_void);
        if raw_handle == 0 || !unsafe { IsWindow(Some(window)) }.as_bool() {
            return Err(AttachError::NoWindow);
        }
        let (process_id, resolved_image) =
            crate::desktop::resolve_identity(window).ok_or(AttachError::NoWindow)?;
        let (process_created, fallback_image) =
            process_identity(process_id).ok_or(AttachError::ProcessUnavailable)?;
        let image_name = if resolved_image.is_empty() {
            fallback_image
        } else {
            resolved_image
        };
        Ok(Self {
            raw_handle,
            process_id,
            process_created,
            image_name,
        })
    }

    pub fn image_name(&self) -> &str {
        &self.image_name
    }

    pub fn raw_handle(&self) -> isize {
        self.raw_handle
    }

    pub fn process_id(&self) -> u32 {
        self.process_id
    }

    pub(crate) fn window(&self) -> HWND {
        HWND(self.raw_handle as *mut c_void)
    }

    pub(crate) fn is_current(&self) -> bool {
        Self::from_raw_handle(self.raw_handle).is_ok_and(|now| now == *self)
    }
}

fn process_identity(process_id: u32) -> Option<(u64, String)> {
    let handle = OwnedHandle(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?,
    );
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetProcessTimes(handle.0, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    let path = String::from_utf16_lossy(&buffer[..(length as usize).min(buffer.len())]);
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    Some((created, mapping::image_file_name(&path)))
}

pub struct WindowsBackend {
    automation: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    target: WindowTarget,
    live: HashMap<ElementHandle, IUIAutomationElement>,
    limits: TraversalLimits,
    apartment: ComApartment,
    uia_unavailable: bool,
}

impl WindowsBackend {
    pub fn attach(target: WindowTarget) -> Result<Self, AttachError> {
        Self::attach_with_limits(target, TraversalLimits::default())
    }

    pub fn attach_with_limits(
        target: WindowTarget,
        limits: TraversalLimits,
    ) -> Result<Self, AttachError> {
        let apartment = ComApartment::enter()?;
        let com = |error: windows::core::Error| AttachError::Com(error.code().0);
        let automation: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }
                .or_else(|_| unsafe {
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                })
                .map_err(com)?;
        let cache = unsafe { automation.CreateCacheRequest() }.map_err(com)?;
        for id in property::CACHED {
            unsafe { cache.AddProperty(UIA_PROPERTY_ID(id)) }.map_err(com)?;
        }
        unsafe {
            cache.SetTreeScope(TreeScope_Subtree).map_err(com)?;
            cache
                .SetTreeFilter(&automation.ControlViewCondition().map_err(com)?)
                .map_err(com)?;
            cache
                .SetAutomationElementMode(AutomationElementMode_Full)
                .map_err(com)?;
        }
        let uia_unavailable = target.image_name.eq_ignore_ascii_case("whatsapp.root.exe");
        Ok(Self {
            automation,
            cache,
            target,
            live: HashMap::new(),
            limits,
            apartment,
            uia_unavailable,
        })
    }

    pub fn target(&self) -> &WindowTarget {
        &self.target
    }

    pub(crate) fn automation(&self) -> &IUIAutomation {
        &self.automation
    }

    fn require_target(&self) -> Result<(), BackendError> {
        let _ = &self.apartment;
        if self.target.is_current() {
            Ok(())
        } else {
            Err(BackendError::Unavailable)
        }
    }

    fn read(
        &self,
        element: &IUIAutomationElement,
        depth: u16,
    ) -> Option<(RawElement, IUIAutomationElement)> {
        let runtime_id = cached(element, property::RUNTIME_ID)?.as_i32_array()?;
        let handle = mapping::handle_from_runtime_id(&runtime_id)?;
        let flag = |id: i32| {
            cached(element, id)
                .and_then(|value| value.as_bool())
                .unwrap_or(false)
        };
        let is_password = flag(property::IS_PASSWORD);
        let expand_state =
            cached(element, property::EXPAND_COLLAPSE_STATE).and_then(|value| value.as_i32());
        let patterns = PatternAvailability {
            invoke: flag(property::IS_INVOKE_PATTERN_AVAILABLE),
            value: flag(property::IS_VALUE_PATTERN_AVAILABLE),
            value_read_only: flag(property::VALUE_IS_READ_ONLY),
            toggle: flag(property::IS_TOGGLE_PATTERN_AVAILABLE),
            expand_collapse: flag(property::IS_EXPAND_COLLAPSE_PATTERN_AVAILABLE),
            expand_collapse_is_leaf: expand_state == Some(mapping::EXPAND_COLLAPSE_LEAF),
            selection_item: flag(property::IS_SELECTION_ITEM_PATTERN_AVAILABLE),
            scroll: flag(property::IS_SCROLL_PATTERN_AVAILABLE),
            scroll_item: flag(property::IS_SCROLL_ITEM_PATTERN_AVAILABLE),
            keyboard_focusable: flag(property::IS_KEYBOARD_FOCUSABLE),
        };
        let value = (patterns.value && !is_password)
            .then(|| current(element, property::VALUE_VALUE).and_then(|value| value.as_string()))
            .flatten();
        let name = unsafe { element.CachedName() }
            .map(|name| String::from_utf16_lossy(&name))
            .unwrap_or_default();
        let automation_id = unsafe { element.CachedAutomationId() }
            .ok()
            .map(|id| String::from_utf16_lossy(&id))
            .filter(|id| !id.is_empty());
        let control_type = unsafe { element.CachedControlType() }
            .map(|id| id.0)
            .unwrap_or(0);
        let rectangle = unsafe { element.CachedBoundingRectangle() }.unwrap_or_default();
        let states = ElementStates {
            enabled: flag(property::IS_ENABLED) && !flag(property::IS_OFFSCREEN),
            focused: flag(property::HAS_KEYBOARD_FOCUS),
            checked: patterns
                .toggle
                .then(|| {
                    cached(element, property::TOGGLE_STATE)
                        .and_then(|value| value.as_i32())
                        .and_then(mapping::toggle_state)
                })
                .flatten(),
            expanded: patterns
                .expand_collapse
                .then(|| expand_state.and_then(mapping::expand_state))
                .flatten(),
            selected: patterns
                .selection_item
                .then(|| {
                    cached(element, property::SELECTION_ITEM_IS_SELECTED)
                        .and_then(|value| value.as_bool())
                })
                .flatten(),
        };
        let raw = RawElement {
            handle,
            depth,
            role: mapping::role_for_control_type(control_type),
            name: if is_password { String::new() } else { name },
            value,
            is_password,
            states,
            capabilities: mapping::capabilities(patterns),
            bounds: Bounds {
                x: rectangle.left,
                y: rectangle.top,
                width: rectangle.right.saturating_sub(rectangle.left),
                height: rectangle.bottom.saturating_sub(rectangle.top),
            },
            automation_id,
        };
        Some((raw, element.clone()))
    }

    fn send_keys(&self, chord: &KeyChord) -> Result<(), BackendError> {
        let window = self.target.window();
        if unsafe { GetForegroundWindow() } != window {
            let _ = unsafe { SetForegroundWindow(window) };
            if unsafe { GetForegroundWindow() } != window {
                return Err(BackendError::Unavailable);
            }
        }
        let inputs: Vec<INPUT> = mapping::key_strokes(chord)
            .into_iter()
            .map(|stroke| {
                let mut flags = KEYBD_EVENT_FLAGS(0);
                if stroke.extended {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                if stroke.key_up {
                    flags |= KEYEVENTF_KEYUP;
                }
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(stroke.virtual_key),
                            wScan: 0,
                            dwFlags: flags,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                }
            })
            .collect();
        let inserted = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if inserted as usize == inputs.len() {
            Ok(())
        } else {
            Err(BackendError::Failed)
        }
    }
}

fn cached(element: &IUIAutomationElement, id: i32) -> Option<OwnedVariant> {
    unsafe { element.GetCachedPropertyValue(UIA_PROPERTY_ID(id)) }
        .ok()
        .map(OwnedVariant)
}

fn current(element: &IUIAutomationElement, id: i32) -> Option<OwnedVariant> {
    unsafe { element.GetCurrentPropertyValue(UIA_PROPERTY_ID(id)) }
        .ok()
        .map(OwnedVariant)
}

fn map_error(error: &windows::core::Error) -> BackendError {
    match error.code().0 as u32 {
        0 => BackendError::Unsupported,
        UIA_E_ELEMENTNOTAVAILABLE => BackendError::StaleElement,
        UIA_E_NOTSUPPORTED | UIA_E_ELEMENTNOTENABLED => BackendError::Unsupported,
        _ => BackendError::Failed,
    }
}

fn pattern<T: Interface>(element: &IUIAutomationElement, id: i32) -> Result<T, BackendError> {
    let unknown = unsafe { element.GetCurrentPattern(UIA_PATTERN_ID(id)) }
        .map_err(|error| map_error(&error))?;
    unknown.cast::<T>().map_err(|_| BackendError::Unsupported)
}

fn scroll_amounts(direction: Direction) -> (ScrollAmount, ScrollAmount) {
    match direction {
        Direction::Up => (ScrollAmount_NoAmount, ScrollAmount_SmallDecrement),
        Direction::Down => (ScrollAmount_NoAmount, ScrollAmount_SmallIncrement),
        Direction::Left => (ScrollAmount_SmallDecrement, ScrollAmount_NoAmount),
        Direction::Right => (ScrollAmount_SmallIncrement, ScrollAmount_NoAmount),
    }
}

fn act(element: &IUIAutomationElement, command: &Command) -> Result<(), BackendError> {
    let result = unsafe {
        match command {
            Command::Invoke => {
                pattern::<IUIAutomationInvokePattern>(element, pattern::INVOKE)?.Invoke()
            }
            Command::Focus => element.SetFocus(),
            Command::Toggle => {
                pattern::<IUIAutomationTogglePattern>(element, pattern::TOGGLE)?.Toggle()
            }
            Command::Expand => {
                pattern::<IUIAutomationExpandCollapsePattern>(element, pattern::EXPAND_COLLAPSE)?
                    .Expand()
            }
            Command::Collapse => {
                pattern::<IUIAutomationExpandCollapsePattern>(element, pattern::EXPAND_COLLAPSE)?
                    .Collapse()
            }
            Command::Select => {
                pattern::<IUIAutomationSelectionItemPattern>(element, pattern::SELECTION_ITEM)?
                    .Select()
            }
            Command::ScrollIntoView => {
                pattern::<IUIAutomationScrollItemPattern>(element, pattern::SCROLL_ITEM)?
                    .ScrollIntoView()
            }
            Command::Scroll(direction) => {
                let (horizontal, vertical) = scroll_amounts(*direction);
                pattern::<IUIAutomationScrollPattern>(element, pattern::SCROLL)?
                    .Scroll(horizontal, vertical)
            }
            Command::SetValue(text) => {
                let set_ok = !text.contains('\n')
                    && pattern::<IUIAutomationValuePattern>(element, pattern::VALUE)
                        .ok()
                        .is_some_and(|vp| vp.SetValue(&BSTR::from(text.as_str())).is_ok());
                if set_ok {
                    Ok(())
                } else {
                    let _ = element.SetFocus();
                    if crate::desktop::replace_focused_with_unicode(text) {
                        Ok(())
                    } else {
                        return Err(BackendError::Failed);
                    }
                }
            }
            Command::Key(_)
            | Command::Navigate(_)
            | Command::Tool { .. }
            | Command::ClickPoint { .. }
            | Command::Drag { .. }
            | Command::SwitchApp(_)
            | Command::TypeText(_) => {
                return Err(BackendError::Unsupported);
            }
        }
    };
    result.map_err(|error| map_error(&error))
}

impl Backend for WindowsBackend {
    fn foreground_application(&self) -> Option<String> {
        Some(WindowTarget::foreground().ok()?.image_name)
    }

    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        self.require_target()?;
        if self.uia_unavailable {
            self.live.clear();
            return Ok(RawSnapshot {
                application: self.target.image_name.clone(),
                elements: Vec::new(),
            });
        }
        let Ok(root) = (unsafe { self.automation.ElementFromHandle(self.target.window()) }) else {
            self.uia_unavailable = true;
            self.live.clear();
            return Ok(RawSnapshot {
                application: self.target.image_name.clone(),
                elements: Vec::new(),
            });
        };
        let Ok(root) = (unsafe { root.BuildUpdatedCache(&self.cache) }) else {
            self.uia_unavailable = true;
            self.live.clear();
            return Ok(RawSnapshot {
                application: self.target.image_name.clone(),
                elements: Vec::new(),
            });
        };
        let mut elements = Vec::new();
        let mut live = HashMap::new();
        let mut pending = vec![(root, 0u16)];
        let mut visited = 0usize;
        while let Some((element, depth)) = pending.pop() {
            visited += 1;
            if visited > self.limits.max_nodes {
                break;
            }
            if let Some((raw, live_element)) = self.read(&element, depth) {
                live.insert(raw.handle.clone(), live_element);
                elements.push(raw);
            }
            if depth >= self.limits.max_depth {
                continue;
            }
            if let Ok(children) = unsafe { element.GetCachedChildren() } {
                let count = unsafe { children.Length() }.unwrap_or(0);
                for index in (0..count).rev() {
                    if let Ok(child) = unsafe { children.GetElement(index) } {
                        pending.push((child, depth + 1));
                    }
                }
            }
        }
        self.live = live;
        Ok(RawSnapshot {
            application: self.target.image_name.clone(),
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        self.require_target()?;
        if let Command::Key(chord) = command {
            return self.send_keys(chord);
        }
        if let Command::TypeText(text) = command {
            if let Ok(focused) = unsafe { self.automation.GetFocusedElement() }
                && current(&focused, property::IS_PASSWORD)
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false)
            {
                return Err(BackendError::Unsupported);
            }
            let _ = crate::desktop::activate_window(self.target.raw_handle);
            return if crate::desktop::type_focused_unicode(text) {
                Ok(())
            } else {
                Err(BackendError::Failed)
            };
        }
        if let Command::ClickPoint { x, y } = command {
            let _ = crate::desktop::activate_window(self.target.raw_handle);
            let (left, top, width, height) =
                crate::desktop::window_rect(self.target.raw_handle).ok_or(BackendError::Failed)?;
            let px = left + ((width * i32::from(*x)) / 1000);
            let py = top + ((height * i32::from(*y)) / 1000);
            return if crate::desktop::click_screen_point(px, py) {
                Ok(())
            } else {
                Err(BackendError::Failed)
            };
        }
        if let Command::Drag {
            from_x,
            from_y,
            to_x,
            to_y,
        } = command
        {
            let _ = crate::desktop::activate_window(self.target.raw_handle);
            let (left, top, width, height) =
                crate::desktop::window_rect(self.target.raw_handle).ok_or(BackendError::Failed)?;
            let sx = left + ((width * i32::from(*from_x)) / 1000);
            let sy = top + ((height * i32::from(*from_y)) / 1000);
            let ex = left + ((width * i32::from(*to_x)) / 1000);
            let ey = top + ((height * i32::from(*to_y)) / 1000);
            return if crate::desktop::drag_screen_points(sx, sy, ex, ey) {
                Ok(())
            } else {
                Err(BackendError::Failed)
            };
        }
        if let Command::SwitchApp(app) = command {
            let win = crate::desktop::find_window(app).ok_or(BackendError::Unavailable)?;
            let _ = crate::desktop::activate_window(win.hwnd);
            let next_target =
                WindowTarget::from_raw_handle(win.hwnd).map_err(|_| BackendError::Unavailable)?;
            self.target = next_target;
            self.live.clear();
            self.uia_unavailable = self
                .target
                .image_name
                .eq_ignore_ascii_case("whatsapp.root.exe");
            return Ok(());
        }
        let element = target
            .and_then(|handle| self.live.get(handle))
            .ok_or(BackendError::StaleElement)?;
        act(element, command)
    }

    fn capture_png_data_url(&mut self) -> Option<String> {
        crate::capture::capture_window_png(self.target.raw_handle, Some(960))
            .ok()
            .map(|frame| frame.to_data_url())
    }

    fn visual_fingerprint(&mut self) -> Option<u64> {
        crate::capture::capture_window_visual_hash(self.target.raw_handle)
    }
}

const _: () = {
    use windows::Win32::UI::Accessibility as uia;
    use windows::Win32::UI::Input::KeyboardAndMouse as keys;
    assert!(uia::UIA_ButtonControlTypeId.0 == mapping::control_type::BUTTON);
    assert!(uia::UIA_EditControlTypeId.0 == mapping::control_type::EDIT);
    assert!(uia::UIA_WindowControlTypeId.0 == mapping::control_type::WINDOW);
    assert!(uia::UIA_AppBarControlTypeId.0 == mapping::control_type::APP_BAR);
    assert!(uia::UIA_RuntimeIdPropertyId.0 == property::RUNTIME_ID);
    assert!(uia::UIA_NamePropertyId.0 == property::NAME);
    assert!(uia::UIA_IsPasswordPropertyId.0 == property::IS_PASSWORD);
    assert!(uia::UIA_ValueValuePropertyId.0 == property::VALUE_VALUE);
    assert!(uia::UIA_ValueIsReadOnlyPropertyId.0 == property::VALUE_IS_READ_ONLY);
    assert!(uia::UIA_ToggleToggleStatePropertyId.0 == property::TOGGLE_STATE);
    assert!(
        uia::UIA_ExpandCollapseExpandCollapseStatePropertyId.0 == property::EXPAND_COLLAPSE_STATE
    );
    assert!(uia::UIA_SelectionItemIsSelectedPropertyId.0 == property::SELECTION_ITEM_IS_SELECTED);
    assert!(uia::UIA_IsKeyboardFocusablePropertyId.0 == property::IS_KEYBOARD_FOCUSABLE);
    assert!(uia::UIA_IsOffscreenPropertyId.0 == property::IS_OFFSCREEN);
    assert!(uia::UIA_IsInvokePatternAvailablePropertyId.0 == property::IS_INVOKE_PATTERN_AVAILABLE);
    assert!(uia::UIA_IsValuePatternAvailablePropertyId.0 == property::IS_VALUE_PATTERN_AVAILABLE);
    assert!(uia::UIA_IsTogglePatternAvailablePropertyId.0 == property::IS_TOGGLE_PATTERN_AVAILABLE);
    assert!(
        uia::UIA_IsExpandCollapsePatternAvailablePropertyId.0
            == property::IS_EXPAND_COLLAPSE_PATTERN_AVAILABLE
    );
    assert!(
        uia::UIA_IsSelectionItemPatternAvailablePropertyId.0
            == property::IS_SELECTION_ITEM_PATTERN_AVAILABLE
    );
    assert!(uia::UIA_IsScrollPatternAvailablePropertyId.0 == property::IS_SCROLL_PATTERN_AVAILABLE);
    assert!(
        uia::UIA_IsScrollItemPatternAvailablePropertyId.0
            == property::IS_SCROLL_ITEM_PATTERN_AVAILABLE
    );
    assert!(uia::UIA_InvokePatternId.0 == pattern::INVOKE);
    assert!(uia::UIA_ValuePatternId.0 == pattern::VALUE);
    assert!(uia::UIA_ScrollPatternId.0 == pattern::SCROLL);
    assert!(uia::UIA_ExpandCollapsePatternId.0 == pattern::EXPAND_COLLAPSE);
    assert!(uia::UIA_SelectionItemPatternId.0 == pattern::SELECTION_ITEM);
    assert!(uia::UIA_TogglePatternId.0 == pattern::TOGGLE);
    assert!(uia::UIA_ScrollItemPatternId.0 == pattern::SCROLL_ITEM);
    assert!(uia::ToggleState_On.0 == 1 && uia::ToggleState_Off.0 == 0);
    assert!(uia::ExpandCollapseState_LeafNode.0 == mapping::EXPAND_COLLAPSE_LEAF);
    assert!(keys::VK_RETURN.0 == mapping::virtual_key::RETURN);
    assert!(keys::VK_CONTROL.0 == mapping::virtual_key::CONTROL);
    assert!(keys::VK_MENU.0 == mapping::virtual_key::MENU);
    assert!(keys::VK_SHIFT.0 == mapping::virtual_key::SHIFT);
    assert!(keys::VK_LWIN.0 == mapping::virtual_key::LWIN);
    assert!(keys::VK_DELETE.0 == mapping::virtual_key::DELETE);
    assert!(keys::VK_PRIOR.0 == mapping::virtual_key::PRIOR);
    assert!(keys::VK_NEXT.0 == mapping::virtual_key::NEXT);
    assert!(keys::VK_F1.0 == mapping::virtual_key::F1);
    assert!(keys::VK_A.0 == mapping::virtual_key::LETTER_A);
    assert!(keys::VK_0.0 == mapping::virtual_key::DIGIT_0);
};
