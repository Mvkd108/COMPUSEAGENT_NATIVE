#![allow(unsafe_code)]

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use compuse_agent::Backend;
use compuse_observer::{
    Consent, FrameSource, Header, Line, Observation, Pump, PumpStats, Signal, lines_from_snapshot,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::UI::Accessibility::{
    CoalesceEventsOptions_Enabled, IUIAutomation6, IUIAutomationCacheRequest, IUIAutomationElement,
    IUIAutomationEventHandler, IUIAutomationEventHandler_Impl,
    IUIAutomationNotificationEventHandler, IUIAutomationNotificationEventHandler_Impl,
    IUIAutomationStructureChangedEventHandler, IUIAutomationStructureChangedEventHandler_Impl,
    NotificationKind, NotificationProcessing, StructureChangeType, TreeScope_Subtree, UIA_EVENT_ID,
    UIA_LiveRegionChangedEventId, UIA_Text_TextChangedEventId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowDisplayAffinity, GetWindowTextW, OBJID_CLIENT, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    WDA_EXCLUDEFROMCAPTURE, WM_GETOBJECT,
};
use windows::core::{BSTR, Interface, Ref, implement};

use crate::uia::{AttachError, WindowTarget, WindowsBackend};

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

#[implement(
    IUIAutomationEventHandler,
    IUIAutomationStructureChangedEventHandler,
    IUIAutomationNotificationEventHandler
)]
struct Relay {
    signals: Sender<Signal>,
}

impl IUIAutomationEventHandler_Impl for Relay_Impl {
    fn HandleAutomationEvent(
        &self,
        _sender: Ref<IUIAutomationElement>,
        _event: UIA_EVENT_ID,
    ) -> windows::core::Result<()> {
        let _ = self.signals.send(Signal::Changed);
        Ok(())
    }
}

impl IUIAutomationStructureChangedEventHandler_Impl for Relay_Impl {
    fn HandleStructureChangedEvent(
        &self,
        _sender: Ref<IUIAutomationElement>,
        _change: StructureChangeType,
        _runtime_id: *const SAFEARRAY,
    ) -> windows::core::Result<()> {
        let _ = self.signals.send(Signal::Changed);
        Ok(())
    }
}

impl IUIAutomationNotificationEventHandler_Impl for Relay_Impl {
    fn HandleNotificationEvent(
        &self,
        _sender: Ref<IUIAutomationElement>,
        _kind: NotificationKind,
        _processing: NotificationProcessing,
        display: &BSTR,
        _activity: &BSTR,
    ) -> windows::core::Result<()> {
        let text = display.display().to_string();
        if !text.trim().is_empty() {
            let _ = self.signals.send(Signal::Announcement(text));
        }
        Ok(())
    }
}

struct WindowSource {
    backend: WindowsBackend,
}

fn window_title(target: &WindowTarget) -> String {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetWindowTextW(target.window(), &mut buffer) };
    let length = usize::try_from(length).unwrap_or(0).min(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

fn excluded_from_capture(target: &WindowTarget) -> bool {
    let mut affinity = 0u32;
    match unsafe { GetWindowDisplayAffinity(target.window(), &mut affinity) } {
        Ok(()) => affinity == WDA_EXCLUDEFROMCAPTURE.0,
        Err(_) => true,
    }
}

impl FrameSource for WindowSource {
    fn header(&mut self) -> Option<Header> {
        let target = self.backend.target();
        if !target.is_current() {
            return None;
        }
        let title = window_title(target);
        Some(Header {
            app: target.image_name().to_owned(),
            container: title.clone(),
            window_title: title,
            excluded_from_capture: excluded_from_capture(target),
        })
    }

    fn lines(&mut self) -> Option<Vec<Line>> {
        self.backend
            .snapshot()
            .ok()
            .map(|snapshot| lines_from_snapshot(&snapshot))
    }
}

fn subscribe(
    backend: &WindowsBackend,
    relay: &IUIAutomationEventHandler,
) -> Result<(), AttachError> {
    let com = |error: windows::core::Error| AttachError::Com(error.code().0);
    let automation = backend.automation();
    let root = unsafe { automation.ElementFromHandle(backend.target().window()) }.map_err(com)?;
    let structure: IUIAutomationStructureChangedEventHandler = relay.cast().map_err(com)?;
    let notification: IUIAutomationNotificationEventHandler = relay.cast().map_err(com)?;
    let no_cache = None::<&IUIAutomationCacheRequest>;
    if let Ok(modern) = automation.cast::<IUIAutomation6>() {
        unsafe {
            let _ = modern.SetCoalesceEvents(CoalesceEventsOptions_Enabled);
            let group = modern.CreateEventHandlerGroup().map_err(com)?;
            for event in [UIA_Text_TextChangedEventId, UIA_LiveRegionChangedEventId] {
                group
                    .AddAutomationEventHandler(event, TreeScope_Subtree, no_cache, relay)
                    .map_err(com)?;
            }
            group
                .AddStructureChangedEventHandler(TreeScope_Subtree, no_cache, &structure)
                .map_err(com)?;
            group
                .AddNotificationEventHandler(TreeScope_Subtree, no_cache, &notification)
                .map_err(com)?;
            modern.AddEventHandlerGroup(&root, &group).map_err(com)?;
        }
        return Ok(());
    }
    unsafe {
        for event in [UIA_Text_TextChangedEventId, UIA_LiveRegionChangedEventId] {
            automation
                .AddAutomationEventHandler(event, &root, TreeScope_Subtree, no_cache, relay)
                .map_err(com)?;
        }
        automation
            .AddStructureChangedEventHandler(&root, TreeScope_Subtree, no_cache, &structure)
            .map_err(com)?;
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

fn nudge_electron_accessibility(target: &WindowTarget) {
    let mut result = 0usize;
    let _ = unsafe {
        SendMessageTimeoutW(
            target.window(),
            WM_GETOBJECT,
            WPARAM(0),
            LPARAM(OBJID_CLIENT.0 as isize),
            SMTO_ABORTIFHUNG,
            250,
            Some(&mut result),
        )
    };
}

fn watch(
    raw_handle: isize,
    consent: Consent,
    timing: WatchTiming,
    signals: Sender<Signal>,
    receiver: Receiver<Signal>,
    out: Sender<Observation>,
    ready: Sender<Result<(), AttachError>>,
) -> PumpStats {
    let attached = WindowTarget::from_raw_handle(raw_handle).and_then(|target| {
        nudge_electron_accessibility(&target);
        WindowsBackend::attach(target)
    });
    let backend = match attached {
        Ok(backend) => backend,
        Err(error) => {
            let _ = ready.send(Err(error));
            return PumpStats::default();
        }
    };
    let relay: IUIAutomationEventHandler = Relay { signals }.into();
    if let Err(error) = subscribe(&backend, &relay) {
        let _ = unsafe { backend.automation().RemoveAllEventHandlers() };
        let _ = ready.send(Err(error));
        return PumpStats::default();
    }
    let _ = ready.send(Ok(()));
    let mut pump = Pump::new(consent, timing.quiet_ms, timing.max_wait_ms);
    let mut source = WindowSource { backend };
    let stats = compuse_observer::run(&mut pump, &mut source, &receiver, &out, &now_ms);
    let _ = unsafe { source.backend.automation().RemoveAllEventHandlers() };
    stats
}

pub struct WindowWatcher {
    signals: Sender<Signal>,
    thread: Option<JoinHandle<PumpStats>>,
}

impl WindowWatcher {
    pub fn start(
        raw_handle: isize,
        consent: Consent,
        timing: WatchTiming,
        out: Sender<Observation>,
    ) -> Result<Self, AttachError> {
        let (signals, receiver) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        let relay_signals = signals.clone();
        let thread = std::thread::Builder::new()
            .name("compuse-uia-watch".to_owned())
            .spawn(move || {
                watch(
                    raw_handle,
                    consent,
                    timing,
                    relay_signals,
                    receiver,
                    out,
                    ready,
                )
            })
            .map_err(|_| AttachError::Com(-1))?;
        match started.recv() {
            Ok(Ok(())) => Ok(Self {
                signals,
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err(AttachError::NoWindow)
            }
        }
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
        let _ = self.signals.send(Signal::Stop);
        self.thread
            .take()
            .and_then(|thread| thread.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for WindowWatcher {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
