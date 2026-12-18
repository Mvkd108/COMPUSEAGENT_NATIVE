#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::num::NonZeroIsize;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, HBRUSH, HDC, HGDIOBJ,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HTCAPTION, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_NCLBUTTONDOWN, WM_SIZE,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{Rect, WebView, WebViewBuilder};

const PANEL_HTML: &str = include_str!("panel_ui.html");
const PANEL_WIDTH: i32 = 468;
const PANEL_HEIGHT: i32 = 54;

const WM_PANEL_TOGGLE: u32 = WM_APP + 10;
const WM_PANEL_SHOW: u32 = WM_APP + 11;
const WM_PANEL_EVAL: u32 = WM_APP + 12;
const WM_PANEL_QUIT: u32 = WM_APP + 14;
const WM_PANEL_DRAG: u32 = WM_APP + 16;
const WM_PANEL_HIDE: u32 = WM_APP + 17;
const WM_PANEL_RESIZE: u32 = WM_APP + 18;

const COLOR_BG: COLORREF = COLORREF(0x0015_100E);
const COLOR_WINDOW_BORDER: u32 = 0x0034_2D27;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelMode {
    #[default]
    Auto,
    Ghost,
    Takeover,
    Point,
}

impl PanelMode {
    pub fn as_cli_mode(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Ghost => Some("background"),
            Self::Takeover => Some("foreground"),
            Self::Point => Some("point"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Dynamic",
            Self::Ghost => "Ghost",
            Self::Takeover => "Takeover",
            Self::Point => "Point",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Auto => {
                "Dynamic: Adapts mid-conversation — say \"take over\", \"drag ...\", \"in the background\", \"show me where\", or ask about your screen."
            }
            Self::Ghost => "Ghost: Acts in background without taking your mouse or stealing focus.",
            Self::Takeover => {
                "Takeover: Uses mouse, drag & keyboard on your active window; yields instantly if you move your mouse."
            }
            Self::Point => "Point: Highlights the matching UI element on screen without clicking.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelEvent {
    Submit(String),
    Voice,
    SeeScreen,
    Commitments,
    ConfigureKey,
    SaveKey(String),
    StopRun(usize),
    SetMode(PanelMode),
}

struct HwndWrapper(HWND);

impl HasWindowHandle for HwndWrapper {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = NonZeroIsize::new(self.0.0 as isize).ok_or(HandleError::Unavailable)?;
        let handle = Win32WindowHandle::new(raw);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

struct PanelState {
    webview: Option<WebView>,
    brush_bg: HBRUSH,
}

pub struct CompanionPanel {
    hwnd: usize,
    thread: Option<JoinHandle<()>>,
}

impl CompanionPanel {
    pub fn start() -> io::Result<(Self, Receiver<PanelEvent>)> {
        let (events_tx, events_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<io::Result<usize>>();
        let thread = thread::Builder::new()
            .name("compuse-panel".to_owned())
            .spawn(move || run_panel_loop(events_tx, ready_tx))?;
        let hwnd = ready_rx
            .recv()
            .map_err(|_| io::Error::other("panel thread exited before ready"))??;
        Ok((
            Self {
                hwnd,
                thread: Some(thread),
            },
            events_rx,
        ))
    }

    pub fn toggle(&self) {
        self.post_empty(WM_PANEL_TOGGLE);
    }

    pub fn show(&self) {
        self.post_empty(WM_PANEL_SHOW);
    }

    pub fn open_setup(&self) {
        self.show();
        self.eval_js("window.__compuse && window.__compuse.openSetup();".to_owned());
    }

    pub fn append_line(&self, speaker: &str, text: &str) {
        let Ok(s) = serde_json::to_string(speaker) else {
            return;
        };
        let Ok(t) = serde_json::to_string(text) else {
            return;
        };
        self.eval_js(format!(
            "window.__compuse && window.__compuse.append({s}, {t});"
        ));
    }

    pub fn set_status(&self, status: &str) {
        let Ok(s) = serde_json::to_string(status) else {
            return;
        };
        self.eval_js(format!(
            "window.__compuse && window.__compuse.setStatus({s});"
        ));
    }

    pub fn set_run(&self, id: Option<usize>) {
        let value = id.unwrap_or(0);
        self.eval_js(format!(
            "window.__compuse && window.__compuse.setRun({value});"
        ));
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn post_empty(&self, msg: u32) {
        if self.hwnd == 0 {
            return;
        }
        let hwnd = HWND(self.hwnd as *mut c_void);
        unsafe {
            let _ = PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0));
        }
    }

    fn eval_js(&self, script: String) {
        if self.hwnd == 0 {
            return;
        }
        let hwnd = HWND(self.hwnd as *mut c_void);
        let ptr = Box::into_raw(Box::new(script)) as isize;
        unsafe {
            if PostMessageW(Some(hwnd), WM_PANEL_EVAL, WPARAM(0), LPARAM(ptr)).is_err() {
                drop(Box::from_raw(ptr as *mut String));
            }
        }
    }

    fn shutdown(&mut self) {
        if self.hwnd != 0 {
            self.post_empty(WM_PANEL_QUIT);
            self.hwnd = 0;
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CompanionPanel {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn apply_win11_frameless_dark(hwnd: HWND) {
    let dark: u32 = 1;
    let corners: u32 = DWMWCP_ROUND.0 as u32;
    let border: u32 = COLOR_WINDOW_BORDER;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corners as *const u32).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

fn handle_ipc_message(raw: &str, hwnd_raw: usize, events: &Sender<PanelEvent>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return;
    };
    let Some(kind) = val.get("type").and_then(serde_json::Value::as_str) else {
        return;
    };
    let hwnd = HWND(hwnd_raw as *mut c_void);
    match kind {
        "drag" => unsafe {
            let _ = PostMessageW(Some(hwnd), WM_PANEL_DRAG, WPARAM(0), LPARAM(0));
        },
        "hide" => unsafe {
            let _ = PostMessageW(Some(hwnd), WM_PANEL_HIDE, WPARAM(0), LPARAM(0));
        },
        "resize" => {
            let w = val
                .get("width")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(PANEL_WIDTH as u64)
                .clamp(54, 560) as usize;
            if let Some(h) = val.get("height").and_then(serde_json::Value::as_u64) {
                let clamped_h = (h as usize).clamp(30, 460) as isize;
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_PANEL_RESIZE, WPARAM(w), LPARAM(clamped_h));
                }
            }
        }
        "submit" => {
            if let Some(text) = val.get("text").and_then(serde_json::Value::as_str) {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    let _ = events.send(PanelEvent::Submit(trimmed.to_owned()));
                }
            }
        }
        "mode" => {
            if let Some(mode) = val.get("mode").and_then(serde_json::Value::as_str) {
                let next = match mode {
                    "ghost" => PanelMode::Ghost,
                    "takeover" => PanelMode::Takeover,
                    "point" => PanelMode::Point,
                    _ => PanelMode::Auto,
                };
                let _ = events.send(PanelEvent::SetMode(next));
            }
        }
        "voice" => {
            let _ = events.send(PanelEvent::Voice);
        }
        "see" => {
            let _ = events.send(PanelEvent::SeeScreen);
        }
        "commitments" => {
            let _ = events.send(PanelEvent::Commitments);
        }
        "configure_key" => {
            let _ = events.send(PanelEvent::ConfigureKey);
        }
        "save_key" => {
            if let Some(key) = val.get("key").and_then(serde_json::Value::as_str) {
                let trimmed = key.trim();
                if !trimmed.is_empty() {
                    let _ = events.send(PanelEvent::SaveKey(trimmed.to_owned()));
                }
            }
        }
        "stop" => {
            if let Some(id) = val.get("id").and_then(serde_json::Value::as_u64) {
                let _ = events.send(PanelEvent::StopRun(id as usize));
            }
        }
        _ => {}
    }
}

fn scale_dip(hwnd: HWND, dip: i32) -> i32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let factor = if dpi == 0 { 96 } else { dpi as i32 };
    (dip * factor + 48) / 96
}

fn run_panel_loop(events: Sender<PanelEvent>, ready: Sender<io::Result<usize>>) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let com_ok = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return;
        }
    };

    let class_name = w!("CompuseCompanionPanel");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(panel_window_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = ((screen_w - PANEL_WIDTH) / 2).max(16);
    let y = (screen_h - PANEL_HEIGHT - 64).max(24);

    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("Compuse"),
            WS_POPUP,
            x,
            y,
            PANEL_WIDTH,
            PANEL_HEIGHT,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    } {
        Ok(h) => h,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return;
        }
    };

    apply_win11_frameless_dark(hwnd);

    let phys_w = scale_dip(hwnd, PANEL_WIDTH);
    let phys_h = scale_dip(hwnd, PANEL_HEIGHT);
    let centered_x = ((screen_w - phys_w) / 2).max(16);
    let anchored_y = (screen_h - phys_h - scale_dip(hwnd, 56)).max(24);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            centered_x,
            anchored_y,
            phys_w,
            phys_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    let mut rect = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut rect) };
    let width = (rect.right - rect.left).max(1) as u32;
    let height = (rect.bottom - rect.top).max(1) as u32;

    let hwnd_raw = hwnd.0 as usize;
    let ipc_events = events.clone();
    let webview = match WebViewBuilder::new()
        .with_html(PANEL_HTML)
        .with_background_color((14, 16, 21, 255))
        .with_bounds(Rect {
            position: PhysicalPosition::new(0, 0).into(),
            size: PhysicalSize::new(width, height).into(),
        })
        .with_ipc_handler(move |request| {
            handle_ipc_message(request.body(), hwnd_raw, &ipc_events);
        })
        .build_as_child(&HwndWrapper(hwnd))
    {
        Ok(wv) => wv,
        Err(error) => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            let _ = ready.send(Err(io::Error::other(format!(
                "webview2 init failed: {error}"
            ))));
            if com_ok {
                unsafe { CoUninitialize() };
            }
            return;
        }
    };

    let brush_bg = unsafe { CreateSolidBrush(COLOR_BG) };
    let state = Box::new(PanelState {
        webview: Some(webview),
        brush_bg,
    });
    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
    }

    let _ = ready.send(Ok(hwnd_raw));

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let mut owned = Box::from_raw(state_ptr);
        owned.webview = None;
        if !owned.brush_bg.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(owned.brush_bg.0));
        }
        if com_ok {
            CoUninitialize();
        }
    }
}

unsafe extern "system" fn panel_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PanelState;
    match msg {
        WM_ERASEBKGND => {
            if let Some(state) = unsafe { ptr.as_ref() } {
                let hdc = HDC(wparam.0 as *mut c_void);
                let mut rect = RECT::default();
                if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                    unsafe {
                        let _ = FillRect(hdc, &rect, state.brush_bg);
                    }
                    return LRESULT(1);
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SIZE => {
            if let Some(state) = unsafe { ptr.as_ref() }
                && let Some(webview) = &state.webview
            {
                let mut rect = RECT::default();
                if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                    let width = (rect.right - rect.left).max(1) as u32;
                    let height = (rect.bottom - rect.top).max(1) as u32;
                    let _ = webview.set_bounds(Rect {
                        position: PhysicalPosition::new(0, 0).into(),
                        size: PhysicalSize::new(width, height).into(),
                    });
                }
            }
            LRESULT(0)
        }
        WM_PANEL_DRAG => {
            unsafe {
                let _ = ReleaseCapture();
                let _ = SendMessageW(
                    hwnd,
                    WM_NCLBUTTONDOWN,
                    Some(WPARAM(HTCAPTION as usize)),
                    Some(LPARAM(0)),
                );
            }
            LRESULT(0)
        }
        WM_PANEL_HIDE => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_PANEL_RESIZE => {
            let new_w = scale_dip(hwnd, wparam.0 as i32);
            let new_h = scale_dip(hwnd, lparam.0 as i32);
            let mut wr = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok() {
                let center_x = (wr.left + wr.right) / 2;
                let new_left = (center_x - new_w / 2).max(12);
                let new_top = (wr.bottom - new_h).max(20);
                unsafe {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        new_left,
                        new_top,
                        new_w,
                        new_h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
            LRESULT(0)
        }
        WM_PANEL_TOGGLE => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            if let Some(state) = unsafe { ptr.as_ref() }
                && let Some(webview) = &state.webview
            {
                let _ =
                    webview.evaluate_script("window.__compuse && window.__compuse.toggleMini();");
            }
            LRESULT(0)
        }
        WM_PANEL_SHOW => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            if let Some(state) = unsafe { ptr.as_ref() }
                && let Some(webview) = &state.webview
            {
                let _ =
                    webview.evaluate_script("window.__compuse && window.__compuse.focusInput();");
            }
            LRESULT(0)
        }
        WM_PANEL_EVAL => {
            let raw = lparam.0 as *mut String;
            if !raw.is_null() {
                let script = unsafe { Box::from_raw(raw) };
                if let Some(state) = unsafe { ptr.as_ref() }
                    && let Some(webview) = &state.webview
                {
                    let _ = webview.evaluate_script(&script);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_PANEL_QUIT => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
