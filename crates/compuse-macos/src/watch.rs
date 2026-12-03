#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use compuse_agent::Backend;
use compuse_observer::{
    Consent, FrameSource, Header, Line, Observation, Pump, PumpStats, Signal, lines_from_snapshot,
};
use objc2_application_services::{AXObserver, AXUIElement};
use objc2_core_foundation::{
    CFDictionary, CFRetained, CFRunLoop, CFString, CFType, kCFRunLoopDefaultMode,
};

use crate::ax::{AttachError, MacBackend, as_string, name};
use crate::mapping::error;

pub const CHANGE_NOTIFICATIONS: [&str; 5] = [
    "AXValueChanged",
    "AXCreated",
    "AXUIElementDestroyed",
    "AXRowCountChanged",
    "AXTitleChanged",
];
pub const ANNOUNCEMENT_NOTIFICATION: &str = "AXAnnouncementRequested";
pub const ANNOUNCEMENT_KEY: &str = "AXAnnouncementKey";
const RUN_LOOP_SLICE_SECONDS: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchTiming {
    pub quiet_ms: u64,
    pub max_wait_ms: u64,
}

impl Default for WatchTiming {
    fn default() -> Self {
        Self {
            quiet_ms: 400,
            max_wait_ms: 3000,
        }
    }
}

fn announcement(info: &CFDictionary) -> Option<String> {
    let key = name(ANNOUNCEMENT_KEY);
    let key_pointer: *const CFString = &*key;
    let value = unsafe { info.value(key_pointer.cast()) };
    let value = NonNull::new(value.cast_mut().cast::<CFType>())?;
    as_string(unsafe { value.as_ref() }).filter(|text| !text.trim().is_empty())
}

unsafe extern "C-unwind" fn relay(
    _observer: NonNull<AXObserver>,
    _element: NonNull<AXUIElement>,
    notification: NonNull<CFString>,
    info: NonNull<CFDictionary>,
    refcon: *mut c_void,
) {
    let Some(signals) = NonNull::new(refcon.cast::<Sender<Signal>>()) else {
        return;
    };
    let signals = unsafe { signals.as_ref() };
    let notification = unsafe { notification.as_ref() }.to_string();
    let signal = if notification == ANNOUNCEMENT_NOTIFICATION {
        match announcement(unsafe { info.as_ref() }) {
            Some(text) => Signal::Announcement(text),
            None => return,
        }
    } else {
        Signal::Changed
    };
    let _ = signals.send(signal);
}

fn listen(
    pid: libc::pid_t,
    signals: Sender<Signal>,
    stop: &AtomicBool,
    ready: &Sender<Result<(), AttachError>>,
) {
    let mut raw: *mut AXObserver = std::ptr::null_mut();
    let status =
        unsafe { AXObserver::create_with_info_callback(pid, Some(relay), NonNull::from(&mut raw)) };
    let Some(observer) = NonNull::new(raw).filter(|_| status.0 == error::SUCCESS) else {
        let _ = ready.send(Err(AttachError::ProcessUnavailable));
        return;
    };
    let observer: CFRetained<AXObserver> = unsafe { CFRetained::from_raw(observer) };
    let application = unsafe { AXUIElement::new_application(pid) };
    let signals = Box::new(signals);
    let refcon: *const Sender<Signal> = &*signals;
    let names: Vec<CFRetained<CFString>> = CHANGE_NOTIFICATIONS
        .iter()
        .chain(std::iter::once(&ANNOUNCEMENT_NOTIFICATION))
        .map(|notification| name(notification))
        .collect();
    let registered: Vec<&CFRetained<CFString>> = names
        .iter()
        .filter(|notification| {
            unsafe {
                observer.add_notification(&application, notification, refcon.cast_mut().cast())
            }
            .0 == error::SUCCESS
        })
        .collect();
    if registered.is_empty() {
        let _ = ready.send(Err(AttachError::ProcessUnavailable));
        return;
    }
    let Some(run_loop) = CFRunLoop::current() else {
        let _ = ready.send(Err(AttachError::ProcessUnavailable));
        return;
    };
    let source = unsafe { observer.run_loop_source() };
    let mode = unsafe { kCFRunLoopDefaultMode };
    run_loop.add_source(Some(&source), mode);
    let _ = ready.send(Ok(()));
    while !stop.load(Ordering::Acquire) {
        let _ = CFRunLoop::run_in_mode(mode, RUN_LOOP_SLICE_SECONDS, false);
    }
    run_loop.remove_source(Some(&source), mode);
    for notification in registered {
        let _ = unsafe { observer.remove_notification(&application, notification) };
    }
    drop(observer);
    drop(signals);
}

struct AppSource {
    backend: MacBackend,
}

impl FrameSource for AppSource {
    fn header(&mut self) -> Option<Header> {
        if !self.backend.alive() {
            return None;
        }
        let title = self.backend.focused_window_title().unwrap_or_default();
        Some(Header {
            app: self.backend.image_name().to_owned(),
            container: title.clone(),
            window_title: title,
            excluded_from_capture: false,
        })
    }

    fn lines(&mut self) -> Option<Vec<Line>> {
        self.backend
            .snapshot()
            .ok()
            .map(|snapshot| lines_from_snapshot(&snapshot))
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

pub struct AppWatcher {
    signals: Sender<Signal>,
    stop: Arc<AtomicBool>,
    listener: Option<JoinHandle<()>>,
    pump: Option<JoinHandle<PumpStats>>,
}

impl AppWatcher {
    pub fn start(
        pid: libc::pid_t,
        consent: Consent,
        timing: WatchTiming,
        out: Sender<Observation>,
    ) -> Result<Self, AttachError> {
        let (signals, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (pump_ready, pump_started) = mpsc::channel();
        let pump = std::thread::Builder::new()
            .name("compuse-ax-pump".to_owned())
            .spawn(move || {
                let backend = match MacBackend::attach(pid) {
                    Ok(backend) => backend,
                    Err(error) => {
                        let _ = pump_ready.send(Err(error));
                        return PumpStats::default();
                    }
                };
                let _ = pump_ready.send(Ok(()));
                let mut pump = Pump::new(consent, timing.quiet_ms, timing.max_wait_ms);
                let mut source = AppSource { backend };
                compuse_observer::run(&mut pump, &mut source, &receiver, &out, &now_ms)
            })
            .map_err(|_| AttachError::ProcessUnavailable)?;
        if let Err(error) = pump_started
            .recv()
            .unwrap_or(Err(AttachError::ProcessUnavailable))
        {
            let _ = pump.join();
            return Err(error);
        }
        let (listen_ready, listen_started) = mpsc::channel();
        let listener_signals = signals.clone();
        let listener_stop = Arc::clone(&stop);
        let spawned = std::thread::Builder::new()
            .name("compuse-ax-listen".to_owned())
            .spawn(move || listen(pid, listener_signals, &listener_stop, &listen_ready));
        let mut watcher = Self {
            signals,
            stop,
            listener: None,
            pump: Some(pump),
        };
        let listener = spawned.map_err(|_| AttachError::ProcessUnavailable)?;
        watcher.listener = Some(listener);
        listen_started
            .recv()
            .unwrap_or(Err(AttachError::ProcessUnavailable))?;
        Ok(watcher)
    }

    pub fn pause(&self) {
        let _ = self.signals.send(Signal::Pause);
    }

    pub fn resume(&self) {
        let _ = self.signals.send(Signal::Resume);
    }

    pub fn stop(mut self) -> PumpStats {
        self.finish()
    }

    fn finish(&mut self) -> PumpStats {
        self.stop.store(true, Ordering::Release);
        let _ = self.signals.send(Signal::Stop);
        if let Some(listener) = self.listener.take() {
            let _ = listener.join();
        }
        self.pump
            .take()
            .and_then(|pump| pump.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for AppWatcher {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
