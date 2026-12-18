#![allow(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::io;
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSApplication,
    NSApplicationActivationPolicy, NSBackingStoreType, NSButton, NSMenu, NSPanel, NSStatusBar,
    NSTextField, NSWindowStyleMask,
};
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

type Request = dyn Fn(String) -> Result<String, String> + Send + Sync;

pub fn job_watch_query(text: &str) -> Option<&str> {
    text.trim()
        .strip_prefix("watch:")
        .or_else(|| text.trim().strip_prefix("wait:"))
        .map(str::trim)
}

thread_local! {
    static CONTROLLER: RefCell<Option<Retained<Controller>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct DrawerRequest {
    generation: u64,
    watch: bool,
}

impl DrawerRequest {
    fn begin(self, watch: bool) -> Self {
        Self {
            generation: self.generation.wrapping_add(1),
            watch,
        }
    }

    fn visibility_change(self) -> Self {
        if self.watch { self } else { self.begin(false) }
    }
}

struct Drawer {
    panel: Retained<NSPanel>,
    input: Retained<NSTextField>,
    result: Retained<NSTextField>,
}

struct PanelState {
    drawer: OnceCell<Drawer>,
    request: Arc<Request>,
    current: Cell<DrawerRequest>,
    recording: Cell<bool>,
    orb: OnceCell<crate::orb::VoiceOrb>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = PanelState]
    struct Controller;

    impl Controller {
        #[unsafe(method(togglePanel:))]
        fn toggle_panel(&self, _sender: Option<&AnyObject>) {
            let Some(drawer) = self.drawer() else { return };
            let state = self.ivars();
            let current = state.current.get();
            let next = current.visibility_change();
            let _ = crate::tts::stop_speaking();
            if next != current {
                state.current.set(next);
                self.clear_result();
            }
            if drawer.panel.isVisible() {
                drawer.panel.orderOut(None);
            } else {
                drawer.panel.makeKeyAndOrderFront(None);
                drawer.panel.makeFirstResponder(Some(&drawer.input));
            }
        }

        #[unsafe(method(stopSpeech:))]
        fn stop_speech(&self, _sender: Option<&AnyObject>) {
            self.interrupt();
        }

        #[unsafe(method(startVoice:))]
        fn start_voice(&self, _sender: Option<&AnyObject>) {
            let Some(drawer) = self.drawer() else { return };
            let state = self.ivars();
            if state.recording.replace(true) {
                return;
            }
            let current = state.current.get().begin(false);
            state.current.set(current);
            let generation = current.generation;
            drawer.panel.orderFrontRegardless();
            state.orb.get_or_init(|| crate::orb::VoiceOrb::new(self.mtm())).show(&drawer.panel);
            drawer.result.setStringValue(&NSString::from_str("Listening…"));
            std::thread::spawn(move || {
                let _ = crate::tts::stop_speaking();
                let mut barge_in = crate::tts::VoiceBargeIn::default();
                let mut endpoint = crate::mic::VoiceEndpoint::default();
                let mut last_update = None::<Instant>;
                let (audio, _) = crate::mic::record_with_screen(Duration::from_secs(4), |samples, duration| {
                    let rms = crate::mic::rms(samples);
                    let _ = barge_in.observe(rms);
                    let now = Instant::now();
                    if last_update.is_none_or(|last| now.duration_since(last) >= Duration::from_millis(33)) {
                        last_update = Some(now);
                        DispatchQueue::main().exec_async(move || {
                            CONTROLLER.with_borrow(|controller| {
                                if let Some(orb) = controller.as_ref().and_then(|controller| controller.ivars().orb.get()) {
                                    orb.set_level(rms);
                                }
                            });
                        });
                    }
                    endpoint.observe(rms, duration)
                });
                DispatchQueue::main().exec_async(move || {
                    CONTROLLER.with_borrow(|controller| {
                        if let Some(controller) = controller {
                            let state = controller.ivars();
                            if let Some(orb) = state.orb.get() {
                                orb.hide();
                            }
                            if state.current.get().generation == generation && let Some(drawer) = state.drawer.get() {
                                drawer.result.setStringValue(&NSString::from_str("Transcribing locally…"));
                            }
                        }
                    });
                });
                let answer = audio.and_then(|recording| crate::stt::transcribe_configured(&recording));
                DispatchQueue::main().exec_async(move || {
                    CONTROLLER.with_borrow(|controller| {
                        if let Some(controller) = controller {
                            controller.ivars().recording.set(false);
                            controller.show_answer(generation, answer, false);
                        }
                    });
                });
            });
        }

        #[unsafe(method(askScreen:))]
        fn ask_screen(&self, _sender: Option<&AnyObject>) {
            let state = self.ivars();
            let Some(drawer) = state.drawer.get() else { return };
            let text = drawer.input.stringValue().to_string();
            drawer.input.setStringValue(&NSString::from_str(""));
            let watch = job_watch_query(&text).is_some();
            let current = state.current.get().begin(watch);
            state.current.set(current);
            let generation = current.generation;
            let _ = crate::tts::stop_speaking();
            drawer.result.setStringValue(&NSString::from_str(if watch {
                "Watching the current app (up to 10 min)…"
            } else {
                "Reading the front window…"
            }));
            let request = Arc::clone(&state.request);
            std::thread::spawn(move || {
                let answer = request(text);
                DispatchQueue::main().exec_async(move || {
                    CONTROLLER.with_borrow(|controller| {
                        if let Some(controller) = controller {
                            controller.show_answer(generation, answer, !watch);
                        }
                    });
                });
            });
        }

        #[unsafe(method(quitCompuse:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            self.interrupt();
            NSApplication::sharedApplication(self.mtm()).stop(None);
        }
    }
);

impl Controller {
    fn drawer(&self) -> Option<&Drawer> {
        let drawer = &self.ivars().drawer;
        if drawer.get().is_none() {
            match create_drawer(self) {
                Ok(created) => {
                    let _ = drawer.set(created);
                }
                Err(error) => eprintln!("Could not initialize companion drawer: {error}"),
            }
        }
        drawer.get()
    }

    fn interrupt(&self) {
        let state = self.ivars();
        state.current.set(state.current.get().begin(false));
        let _ = crate::tts::stop_speaking();
        self.clear_result();
    }

    fn clear_result(&self) {
        if let Some(drawer) = self.ivars().drawer.get() {
            drawer
                .result
                .setStringValue(&NSString::from_str("Ask about the current window."));
        }
    }

    fn show_answer(&self, generation: u64, answer: Result<String, String>, speak: bool) {
        let state = self.ivars();
        if generation != state.current.get().generation {
            return;
        }
        let Some(drawer) = state.drawer.get() else {
            return;
        };
        let text = match answer {
            Ok(answer) => {
                if speak {
                    let _ = crate::tts::speak(&answer);
                }
                answer
            }
            Err(error) => error,
        };
        drawer.result.setStringValue(&NSString::from_str(&text));
    }
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(PartialEq, Eq)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

const DRAWER_HOTKEY: HotKeyId = HotKeyId {
    signature: u32::from_be_bytes(*b"Cmps"),
    id: 1,
};
const VOICE_HOTKEY: HotKeyId = HotKeyId {
    id: 2,
    ..DRAWER_HOTKEY
};
const COMMAND_KEY: u32 = 1 << 8;
const OPTION_KEY: u32 = 1 << 11;
const CONTROL_KEY: u32 = 1 << 12;
const SPACE_KEY: u32 = 0x31;
const V_KEY: u32 = 0x09;

fn resolve_voice_key(mut is_v: impl FnMut(u16) -> bool) -> u32 {
    (0..128).find(|&key| is_v(key)).map_or(V_KEY, u32::from)
}

fn voice_key() -> u32 {
    use std::ptr::NonNull;

    let Some(source) = NonNull::new(unsafe { TISCopyCurrentKeyboardLayoutInputSource() }) else {
        return V_KEY;
    };
    let source = unsafe { CFRetained::from_raw(source) };
    let layout =
        unsafe { TISGetInputSourceProperty(&source, kTISPropertyUnicodeKeyLayoutData).as_ref() };
    let Some(layout) = layout.filter(|layout| layout.length() > 0) else {
        return V_KEY;
    };
    let keyboard_type = u32::from(unsafe { LMGetKbdType() });
    resolve_voice_key(|key| {
        let mut dead_key = 0;
        let mut length = 0;
        let mut chars = [0u16; 4];
        let status = unsafe {
            UCKeyTranslate(
                layout.byte_ptr(),
                key,
                0,
                0,
                keyboard_type,
                1,
                &mut dead_key,
                chars.len(),
                &mut length,
                chars.as_mut_ptr(),
            )
        };
        status == 0 && length == 1 && matches!(chars[0], 0x56 | 0x76)
    })
}

fn hotkey_action(id: HotKeyId) -> Option<Sel> {
    match id {
        DRAWER_HOTKEY => Some(sel!(togglePanel:)),
        VOICE_HOTKEY => Some(sel!(startVoice:)),
        _ => None,
    }
}

type EventRef = *mut c_void;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut CFType;
    fn TISGetInputSourceProperty(source: &CFType, property: *const CFString) -> *const CFData;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard_type: u32,
        options: u32,
        dead_key: *mut u32,
        capacity: usize,
        length: *mut usize,
        chars: *mut u16,
    ) -> i32;
    fn GetApplicationEventTarget() -> EventRef;
    fn InstallEventHandler(
        target: EventRef,
        handler: extern "C" fn(EventRef, EventRef, *mut c_void) -> i32,
        count: u32,
        types: *const EventType,
        context: *mut c_void,
        out: *mut EventRef,
    ) -> i32;
    fn RemoveEventHandler(handler: EventRef) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: HotKeyId,
        target: EventRef,
        options: u32,
        out: *mut EventRef,
    ) -> i32;
    fn UnregisterEventHotKey(hotkey: EventRef) -> i32;
    fn GetEventParameter(
        event: EventRef,
        name: u32,
        kind: u32,
        actual_type: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
}

extern "C" fn on_hotkey(_next: EventRef, event: EventRef, _context: *mut c_void) -> i32 {
    let mut id = HotKeyId {
        signature: 0,
        id: 0,
    };
    let status = unsafe {
        GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"),
            u32::from_be_bytes(*b"hkid"),
            null_mut(),
            std::mem::size_of::<HotKeyId>(),
            null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != 0 {
        return -9874;
    }
    let Some(action) = hotkey_action(id) else {
        return -9874;
    };
    CONTROLLER.with_borrow(|controller| {
        if let Some(controller) = controller {
            if action == sel!(togglePanel:) {
                controller.toggle_panel(action, None);
            } else {
                controller.start_voice(action, None);
            }
        }
    });
    0
}

struct Hotkey {
    handler: EventRef,
    drawer: EventRef,
    voice: EventRef,
}

impl Hotkey {
    fn register() -> io::Result<Self> {
        let mut handle = Self {
            handler: null_mut(),
            drawer: null_mut(),
            voice: null_mut(),
        };
        let event = EventType {
            class: u32::from_be_bytes(*b"keyb"),
            kind: 5,
        };
        let target = unsafe { GetApplicationEventTarget() };
        let error = unsafe {
            InstallEventHandler(
                target,
                on_hotkey,
                1,
                &event,
                null_mut(),
                &mut handle.handler,
            )
        };
        if error != 0 {
            return Err(io::Error::other(format!(
                "hotkey handler registration failed ({error})"
            )));
        }
        let error = unsafe {
            RegisterEventHotKey(
                SPACE_KEY,
                OPTION_KEY | CONTROL_KEY,
                DRAWER_HOTKEY,
                target,
                0,
                &mut handle.drawer,
            )
        };
        if error != 0 {
            return Err(io::Error::other(format!(
                "Control-Option-Space registration failed ({error})"
            )));
        }
        let error = unsafe {
            RegisterEventHotKey(
                voice_key(),
                COMMAND_KEY | OPTION_KEY,
                VOICE_HOTKEY,
                target,
                0,
                &mut handle.voice,
            )
        };
        if error != 0 {
            eprintln!("Command-Option-V unavailable ({error}); use the Compuse menu.");
        }
        Ok(handle)
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        unsafe {
            for hotkey in [self.voice, self.drawer] {
                if !hotkey.is_null() {
                    UnregisterEventHotKey(hotkey);
                }
            }
            if !self.handler.is_null() {
                RemoveEventHandler(self.handler);
            }
        }
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn create_drawer(controller: &Controller) -> io::Result<Drawer> {
    let mtm = controller.mtm();
    let panel = unsafe {
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(0., 0., 460., 214.),
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setReleasedWhenClosed(false);
        panel
    };
    panel.setTitle(&NSString::from_str("Compuse Companion"));
    let appearance = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
    panel.setAppearance(appearance.as_deref());
    panel.setFloatingPanel(true);
    panel.setHidesOnDeactivate(false);
    panel.center();
    let content = panel
        .contentView()
        .ok_or_else(|| io::Error::other("panel has no content view"))?;
    let input = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(18., 164., 424., 28.));
    input.setPlaceholderString(Some(&NSString::from_str(
        "Ask a question about the front window",
    )));
    let result =
        NSTextField::labelWithString(&NSString::from_str("Ask about the current window."), mtm);
    result.setFrame(rect(18., 14., 424., 98.));
    result.setMaximumNumberOfLines(5);
    result.setSelectable(true);
    content.addSubview(&input);
    content.addSubview(&result);
    let target: &AnyObject = controller;
    unsafe {
        input.setTarget(Some(target));
        input.setAction(Some(sel!(askScreen:)));
    }
    for (label, action, x) in [
        ("Ask Screen", sel!(askScreen:), 18.),
        ("Stop Speech", sel!(stopSpeech:), 130.),
    ] {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(label),
                Some(target),
                Some(action),
                mtm,
            )
        };
        button.setFrame(rect(x, 121., 106., 30.));
        content.addSubview(&button);
    }
    Ok(Drawer {
        panel,
        input,
        result,
    })
}

pub fn run(
    request: impl Fn(String) -> Result<String, String> + Send + Sync + 'static,
) -> io::Result<()> {
    let mtm =
        MainThreadMarker::new().ok_or_else(|| io::Error::other("tray requires the main thread"))?;
    let app = NSApplication::sharedApplication(mtm);
    if !app.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
        return Err(io::Error::other(
            "could not initialize accessory application",
        ));
    }
    let allocated = Controller::alloc(mtm).set_ivars(PanelState {
        drawer: OnceCell::new(),
        request: Arc::new(request),
        current: Cell::new(DrawerRequest::default()),
        recording: Cell::new(false),
        orb: OnceCell::new(),
    });
    let controller: Retained<Controller> = unsafe { msg_send![super(allocated), init] };
    let status_bar = NSStatusBar::systemStatusBar();
    let item = status_bar.statusItemWithLength(-1.);
    let button = item
        .button(mtm)
        .ok_or_else(|| io::Error::other("status item has no button"))?;
    button.setTitle(&NSString::from_str("Compuse"));
    let menu = NSMenu::new(mtm);
    let hotkey = Hotkey::register()?;
    let voice_title = if hotkey.voice.is_null() {
        "Start Voice"
    } else {
        "Start Voice (⌘⌥V)"
    };
    for (title, action) in [
        ("Toggle Companion Panel (⌃⌥Space)", sel!(togglePanel:)),
        (voice_title, sel!(startVoice:)),
        ("Stop Speech", sel!(stopSpeech:)),
        ("Quit Compuse", sel!(quitCompuse:)),
    ] {
        add_menu_item(&menu, &controller, title, action);
    }
    item.setMenu(Some(&menu));
    CONTROLLER.with_borrow_mut(|slot| *slot = Some(controller));
    app.run();
    drop(hotkey);
    CONTROLLER.with_borrow_mut(|slot| *slot = None);
    status_bar.removeStatusItem(&item);
    crate::tts::stop_speaking()
}

fn add_menu_item(menu: &NSMenu, controller: &Controller, title: &str, action: Sel) {
    unsafe {
        let item = menu.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(""),
        );
        item.setTarget(Some(controller));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_and_showing_the_drawer_preserves_watch_generation() {
        let question = DrawerRequest::default().begin(false);
        assert_ne!(question.visibility_change().generation, question.generation);
        let watch = question.begin(true);
        assert_eq!(
            watch.visibility_change().visibility_change().generation,
            watch.generation
        );
        assert_ne!(watch.begin(false).generation, watch.generation);
    }

    #[test]
    fn voice_key_uses_the_layout_mapping_or_falls_back_to_ansi() {
        assert_eq!(resolve_voice_key(|key| key == 0x2f), 0x2f);
        assert_eq!(resolve_voice_key(|_| false), V_KEY);
    }

    #[test]
    fn job_watch_prefixes_match_windows() {
        assert_eq!(
            job_watch_query(" watch: Report Ready "),
            Some("Report Ready")
        );
        assert_eq!(job_watch_query("wait: Finder"), Some("Finder"));
        assert_eq!(job_watch_query("watch: "), Some(""));
        assert_eq!(job_watch_query("watch this window"), None);
    }

    #[test]
    fn voice_and_drawer_hotkeys_dispatch_separately() {
        assert_eq!(hotkey_action(DRAWER_HOTKEY), Some(sel!(togglePanel:)));
        assert_eq!(hotkey_action(VOICE_HOTKEY), Some(sel!(startVoice:)));
        assert_eq!(
            hotkey_action(HotKeyId {
                signature: 0,
                ..VOICE_HOTKEY
            }),
            None
        );
    }
}
