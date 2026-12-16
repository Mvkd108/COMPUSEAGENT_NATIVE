#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DeleteObject, FF_SWISS, FW_NORMAL, FW_SEMIBOLD, HGDIOBJ, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GWLP_USERDATA, GWLP_WNDPROC,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, HMENU,
    IsWindowVisible, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN,
    SW_HIDE, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW,
    ShowWindow, TranslateMessage, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY,
    WM_KEYDOWN, WM_SETFONT, WNDCLASSW, WNDPROC, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, w};

const PANEL_WIDTH: i32 = 460;
const PANEL_HEIGHT: i32 = 560;
const MARGIN: i32 = 12;

const WM_PANEL_TOGGLE: u32 = WM_APP + 10;
const WM_PANEL_SHOW: u32 = WM_APP + 11;
const WM_PANEL_APPEND: u32 = WM_APP + 12;
const WM_PANEL_STATUS: u32 = WM_APP + 13;
const WM_PANEL_QUIT: u32 = WM_APP + 14;

const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;

const ID_BTN_SEND: usize = 2001;
const ID_BTN_VOICE: usize = 2002;
const ID_BTN_SEE: usize = 2003;
const ID_BTN_COMMITMENTS: usize = 2004;
const ID_BTN_KEY: usize = 2005;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelEvent {
    Submit(String),
    Voice,
    SeeScreen,
    Commitments,
    ConfigureKey,
}

struct PanelState {
    events: Sender<PanelEvent>,
    status_label: HWND,
    transcript: HWND,
    input: HWND,
    orig_input_proc: WNDPROC,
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

    pub fn append_line(&self, speaker: &str, text: &str) {
        let formatted = format!("[{speaker}] {}\r\n", text.replace('\n', "\r\n"));
        self.post_string(WM_PANEL_APPEND, formatted);
    }

    pub fn set_status(&self, status: &str) {
        self.post_string(WM_PANEL_STATUS, format!("Compuse Companion — {status}"));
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

    fn post_string(&self, msg: u32, value: String) {
        if self.hwnd == 0 {
            return;
        }
        let ptr = Box::into_raw(Box::new(value)) as isize;
        let hwnd = HWND(self.hwnd as *mut c_void);
        let posted = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(ptr)) };
        if posted.is_err() {
            unsafe {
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

fn run_panel_loop(events: Sender<PanelEvent>, ready: Sender<io::Result<usize>>) {
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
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
    let x = (screen_w - PANEL_WIDTH - 20).max(0);
    let y = (screen_h - PANEL_HEIGHT - 64).max(20);

    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("Compuse — Windows AI Companion"),
            WS_CAPTION | WS_SYSMENU | WS_BORDER,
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
            return;
        }
    };

    let inner_w = PANEL_WIDTH - 16 - (MARGIN * 2);
    let status_label = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Compuse Companion — Ready (Ctrl+Alt+Space)"),
            WS_CHILD | WS_VISIBLE,
            MARGIN,
            MARGIN,
            inner_w,
            24,
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        )
    };
    let transcript = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(
                "Welcome to Compuse (Windows BYOK Companion).\r\nType a task, ? visual question, commitments, or do:1 below.\r\n\r\n"
            ),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32),
            MARGIN,
            40,
            inner_w,
            378,
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        )
    };

    let btn_y = 426;
    let btn_h = 28;
    let btn_w = (inner_w - 18) / 4;
    let btn_voice = create_button(
        hwnd,
        hinstance.into(),
        "Voice",
        [MARGIN, btn_y, btn_w, btn_h],
        ID_BTN_VOICE,
    );
    let btn_see = create_button(
        hwnd,
        hinstance.into(),
        "See Screen",
        [MARGIN + btn_w + 6, btn_y, btn_w, btn_h],
        ID_BTN_SEE,
    );
    let btn_comm = create_button(
        hwnd,
        hinstance.into(),
        "Commitments",
        [MARGIN + (btn_w + 6) * 2, btn_y, btn_w, btn_h],
        ID_BTN_COMMITMENTS,
    );
    let btn_key = create_button(
        hwnd,
        hinstance.into(),
        "API Key",
        [MARGIN + (btn_w + 6) * 3, btn_y, btn_w, btn_h],
        ID_BTN_KEY,
    );

    let input_y = 464;
    let send_w = 72;
    let input = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            MARGIN,
            input_y,
            inner_w - send_w - 8,
            30,
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        )
    };
    let btn_send = create_button(
        hwnd,
        hinstance.into(),
        "Send",
        [MARGIN + inner_w - send_w, input_y, send_w, 30],
        ID_BTN_SEND,
    );

    let (Ok(status_label), Ok(transcript), Ok(input)) = (status_label, transcript, input) else {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        let _ = ready.send(Err(io::Error::other("could not create panel controls")));
        return;
    };

    let font_ui = create_segoe_font(-15, FW_NORMAL.0 as i32);
    let font_bold = create_segoe_font(-15, FW_SEMIBOLD.0 as i32);
    apply_font(status_label, font_bold);
    apply_font(transcript, font_ui);
    apply_font(input, font_ui);
    for ctrl in [btn_voice, btn_see, btn_comm, btn_key, btn_send]
        .into_iter()
        .flatten()
    {
        apply_font(ctrl, font_ui);
    }

    let orig_raw = unsafe {
        SetWindowLongPtrW(
            input,
            GWLP_WNDPROC,
            input_subclass_proc as *const () as isize,
        )
    };
    let orig_input_proc: WNDPROC = unsafe { std::mem::transmute(orig_raw) };

    let state = Box::new(PanelState {
        events,
        status_label,
        transcript,
        input,
        orig_input_proc,
    });
    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        SetWindowLongPtrW(input, GWLP_USERDATA, state_ptr as isize);
    }

    let _ = ready.send(Ok(hwnd.0 as usize));

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        if !font_ui.is_invalid() {
            let _ = DeleteObject(font_ui);
        }
        if !font_bold.is_invalid() {
            let _ = DeleteObject(font_bold);
        }
        drop(Box::from_raw(state_ptr));
    }
}

fn create_button(
    parent: HWND,
    hinstance: windows::Win32::Foundation::HINSTANCE,
    label: &str,
    bounds: [i32; 4],
    id: usize,
) -> Option<HWND> {
    let [x, y, w, h] = bounds;
    let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            PCWSTR(wide.as_ptr()),
            WS_CHILD | WS_VISIBLE,
            x,
            y,
            w,
            h,
            Some(parent),
            Some(HMENU(id as *mut c_void)),
            Some(hinstance),
            None,
        )
    }
    .ok()
}

fn create_segoe_font(height: i32, weight: i32) -> HGDIOBJ {
    let font = unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            w!("Segoe UI"),
        )
    };
    HGDIOBJ(font.0)
}

fn apply_font(hwnd: HWND, font: HGDIOBJ) {
    if !font.is_invalid() {
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }
}

fn read_edit_text(edit: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(edit) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = unsafe { GetWindowTextW(edit, &mut buf) };
    String::from_utf16_lossy(&buf[..copied as usize])
}

fn submit_input(state: &PanelState) {
    let text = read_edit_text(state.input);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    unsafe {
        let _ = SetWindowTextW(state.input, w!(""));
    }
    let _ = state.events.send(PanelEvent::Submit(trimmed.to_owned()));
}

unsafe extern "system" fn input_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PanelState;
    if msg == WM_KEYDOWN {
        let key = wparam.0 as u16;
        if key == VK_RETURN.0 {
            if let Some(state) = unsafe { ptr.as_ref() } {
                submit_input(state);
            }
            return LRESULT(0);
        }
        if key == VK_ESCAPE.0 {
            if let Some(state) = unsafe { ptr.as_ref() } {
                let _ = state;
            }
            let parent = unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) };
            if let Ok(p) = parent {
                unsafe {
                    let _ = ShowWindow(p, SW_HIDE);
                }
            }
            return LRESULT(0);
        }
    }
    if let Some(state) = unsafe { ptr.as_ref() } {
        return unsafe { CallWindowProcW(state.orig_input_proc, hwnd, msg, wparam, lparam) };
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn panel_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PanelState;
    match msg {
        WM_PANEL_TOGGLE => {
            let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
            if visible {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            } else {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(hwnd);
                }
                if let Some(state) = unsafe { ptr.as_ref() } {
                    unsafe {
                        let _ = SetFocus(Some(state.input));
                    }
                }
            }
            LRESULT(0)
        }
        WM_PANEL_SHOW => {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            if let Some(state) = unsafe { ptr.as_ref() } {
                unsafe {
                    let _ = SetFocus(Some(state.input));
                }
            }
            LRESULT(0)
        }
        WM_PANEL_APPEND => {
            let raw = lparam.0 as *mut String;
            if !raw.is_null() {
                let line = unsafe { Box::from_raw(raw) };
                if let Some(state) = unsafe { ptr.as_ref() } {
                    let end = unsafe { GetWindowTextLengthW(state.transcript) } as usize;
                    let wide: Vec<u16> = line.encode_utf16().chain(std::iter::once(0)).collect();
                    unsafe {
                        let _ = SendMessageW(
                            state.transcript,
                            EM_SETSEL,
                            Some(WPARAM(end)),
                            Some(LPARAM(end as isize)),
                        );
                        let _ = SendMessageW(
                            state.transcript,
                            EM_REPLACESEL,
                            Some(WPARAM(0)),
                            Some(LPARAM(wide.as_ptr() as isize)),
                        );
                    }
                }
            }
            LRESULT(0)
        }
        WM_PANEL_STATUS => {
            let raw = lparam.0 as *mut String;
            if !raw.is_null() {
                let text = unsafe { Box::from_raw(raw) };
                if let Some(state) = unsafe { ptr.as_ref() } {
                    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                    unsafe {
                        let _ = SetWindowTextW(state.status_label, PCWSTR(wide.as_ptr()));
                    }
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xffff;
            if let Some(state) = unsafe { ptr.as_ref() } {
                match cmd {
                    ID_BTN_SEND => submit_input(state),
                    ID_BTN_VOICE => {
                        let _ = state.events.send(PanelEvent::Voice);
                    }
                    ID_BTN_SEE => {
                        let _ = state.events.send(PanelEvent::SeeScreen);
                    }
                    ID_BTN_COMMITMENTS => {
                        let _ = state.events.send(PanelEvent::Commitments);
                    }
                    ID_BTN_KEY => {
                        let _ = state.events.send(PanelEvent::ConfigureKey);
                    }
                    _ => {}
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
