#![allow(unsafe_code)]

use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CW_USEDEFAULT, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    IDI_APPLICATION, LoadIconW, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, SetWindowLongPtrW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu,
    TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCWSTR, w};

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_TRAY_UPDATE_TIP: u32 = WM_APP + 2;

const HOTKEY_PAUSE: i32 = 1;
const HOTKEY_STATUS: i32 = 2;
const HOTKEY_COMMAND: i32 = 3;
const HOTKEY_VOICE: i32 = 4;

const MENU_TOGGLE_PAUSE: usize = 1001;
const MENU_SHOW_STATUS: usize = 1002;
const MENU_COMMAND: usize = 1004;
const MENU_VOICE: usize = 1005;
const MENU_CONFIGURE_KEY: usize = 1006;
const MENU_QUIT: usize = 1003;

const VK_SPACE_CODE: u32 = 0x20;

const TRAY_UID: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    TogglePause,
    ShowStatus,
    PromptCommand,
    VoiceCommand,
    ConfigureKey,
    Quit,
}

struct WindowState {
    events: Sender<TrayEvent>,
    nid: NOTIFYICONDATAW,
}

pub struct TrayHandle {
    hwnd: usize,
    thread: Option<JoinHandle<()>>,
}

impl TrayHandle {
    pub fn start(initial_tip: &str) -> io::Result<(Self, Receiver<TrayEvent>)> {
        let (events_tx, events_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<io::Result<usize>>();
        let tip = initial_tip.to_owned();

        let thread = thread::Builder::new()
            .name("compuse-tray".to_owned())
            .spawn(move || run_tray_loop(&tip, events_tx, ready_tx))?;

        let hwnd = ready_rx
            .recv()
            .map_err(|_| io::Error::other("tray thread exited before initializing"))??;

        Ok((
            Self {
                hwnd,
                thread: Some(thread),
            },
            events_rx,
        ))
    }

    pub fn set_tooltip(&self, tip: &str) {
        if self.hwnd == 0 {
            return;
        }
        let boxed = Box::new(tip.to_owned());
        let ptr = Box::into_raw(boxed) as isize;
        let hwnd = HWND(self.hwnd as *mut core::ffi::c_void);
        let posted =
            unsafe { PostMessageW(Some(hwnd), WM_TRAY_UPDATE_TIP, WPARAM(0), LPARAM(ptr)) };
        if posted.is_err() {
            unsafe {
                drop(Box::from_raw(ptr as *mut String));
            }
        }
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.hwnd != 0 {
            let hwnd = HWND(self.hwnd as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            self.hwnd = 0;
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn encode_tip(text: &str) -> [u16; 128] {
    let mut buf = [0u16; 128];
    for (slot, unit) in buf.iter_mut().take(127).zip(text.encode_utf16()) {
        *slot = unit;
    }
    buf
}

fn run_tray_loop(initial_tip: &str, events: Sender<TrayEvent>, ready: Sender<io::Result<usize>>) {
    let class_name = w!("CompuseTrayWindow");
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(handle) => handle,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
            return;
        }
    };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let hwnd = match unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            w!("Compuse"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    } {
        Ok(hwnd) => hwnd,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
            return;
        }
    };

    let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
    let mut nid = NOTIFYICONDATAW {
        cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: icon,
        szTip: encode_tip(initial_tip),
        ..Default::default()
    };

    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
    if !added {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        let _ = ready.send(Err(io::Error::other("Shell_NotifyIconW(NIM_ADD) failed")));
        return;
    }

    let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    unsafe {
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_PAUSE, modifiers, u32::from(b'P'));
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_STATUS, modifiers, u32::from(b'S'));
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_COMMAND, modifiers, VK_SPACE_CODE);
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_VOICE, modifiers, u32::from(b'V'));
    }

    let state = Box::new(WindowState { events, nid });
    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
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
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_PAUSE);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_STATUS);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_COMMAND);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_VOICE);
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
        if !ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let boxed = Box::from_raw(ptr);
            nid = boxed.nid;
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
            if let Some(state) = unsafe { ptr.as_ref() } {
                let id = i32::try_from(wparam.0).unwrap_or(-1);
                match id {
                    HOTKEY_PAUSE => {
                        let _ = state.events.send(TrayEvent::TogglePause);
                    }
                    HOTKEY_STATUS => {
                        let _ = state.events.send(TrayEvent::ShowStatus);
                    }
                    HOTKEY_COMMAND => {
                        let _ = state.events.send(TrayEvent::PromptCommand);
                    }
                    HOTKEY_VOICE => {
                        let _ = state.events.send(TrayEvent::VoiceCommand);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let event = u32::try_from(lparam.0 & 0xffff).unwrap_or(0);
            if event == WM_RBUTTONUP {
                show_context_menu(hwnd);
            } else if event == WM_LBUTTONDBLCLK {
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if let Some(state) = unsafe { ptr.as_ref() } {
                    let _ = state.events.send(TrayEvent::ShowStatus);
                }
            }
            LRESULT(0)
        }
        WM_TRAY_UPDATE_TIP => {
            let tip_ptr = lparam.0 as *mut String;
            if !tip_ptr.is_null() {
                let tip = unsafe { Box::from_raw(tip_ptr) };
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
                if let Some(state) = unsafe { ptr.as_mut() } {
                    state.nid.szTip = encode_tip(&tip);
                    unsafe {
                        let _ = Shell_NotifyIconW(NIM_MODIFY, &state.nid);
                    }
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xffff;
            let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WindowState;
            if let Some(state) = unsafe { ptr.as_ref() } {
                match cmd {
                    MENU_TOGGLE_PAUSE => {
                        let _ = state.events.send(TrayEvent::TogglePause);
                    }
                    MENU_SHOW_STATUS => {
                        let _ = state.events.send(TrayEvent::ShowStatus);
                    }
                    MENU_COMMAND => {
                        let _ = state.events.send(TrayEvent::PromptCommand);
                    }
                    MENU_VOICE => {
                        let _ = state.events.send(TrayEvent::VoiceCommand);
                    }
                    MENU_CONFIGURE_KEY => {
                        let _ = state.events.send(TrayEvent::ConfigureKey);
                    }
                    MENU_QUIT => {
                        let _ = state.events.send(TrayEvent::Quit);
                        unsafe {
                            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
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

fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    unsafe {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_COMMAND,
            PCWSTR(w!("Quick Command (Ctrl+Alt+Space)").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_VOICE,
            PCWSTR(w!("Voice Command (Ctrl+Alt+V)").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_TOGGLE_PAUSE,
            PCWSTR(w!("Pause / Resume (Ctrl+Alt+P)").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_CONFIGURE_KEY,
            PCWSTR(w!("Configure API Key...").as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_SHOW_STATUS,
            PCWSTR(w!("Show Switchboard (Ctrl+Alt+S)").as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, PCWSTR(w!("Quit").as_ptr()));
        let mut point = POINT::default();
        if GetCursorPos(&mut point).is_ok() {
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                point.x,
                point.y,
                Some(0),
                hwnd,
                None,
            );
        }
        let _ = DestroyMenu(menu);
    }
}
