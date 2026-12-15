#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
    EndPaint, FF_SWISS, FW_SEMIBOLD, FillRect, HGDIOBJ, InvalidateRect, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetSystemMetrics, GetWindowLongPtrW, MSG, PostMessageW, PostQuitMessage,
    RegisterClassW, SM_CXSCREEN, SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_BORDER,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

const PILL_WIDTH: i32 = 380;
const PILL_HEIGHT: i32 = 38;
const BG_COLOR: COLORREF = COLORREF(0x0024_1E1A);
const TEXT_COLOR: COLORREF = COLORREF(0x00FF_F8F0);
const WM_PILL_SET_TEXT: u32 = WM_APP + 10;

pub struct StatusPill {
    hwnd: usize,
    thread: Option<JoinHandle<()>>,
}

impl StatusPill {
    pub fn show(initial_text: &str) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel::<io::Result<usize>>();
        let text = initial_text.to_owned();
        let thread = thread::Builder::new()
            .name("compuse-pill".to_owned())
            .spawn(move || run_pill_loop(&text, tx))?;
        let hwnd = rx
            .recv()
            .map_err(|_| io::Error::other("pill thread exited early"))??;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }

    pub fn set_text(&self, text: &str) {
        if self.hwnd == 0 {
            return;
        }
        let boxed = Box::new(text.to_owned());
        let ptr = Box::into_raw(boxed) as isize;
        let hwnd = HWND(self.hwnd as *mut c_void);
        if unsafe { PostMessageW(Some(hwnd), WM_PILL_SET_TEXT, WPARAM(0), LPARAM(ptr)) }.is_err() {
            unsafe {
                drop(Box::from_raw(ptr as *mut String));
            }
        }
    }

    pub fn close(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.hwnd != 0 {
            let hwnd = HWND(self.hwnd as *mut c_void);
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

impl Drop for StatusPill {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_pill_loop(initial_text: &str, ready: mpsc::Sender<io::Result<usize>>) {
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
            return;
        }
    };
    let class_name = w!("CompuseStatusPill");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(pill_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let x = ((screen_w - PILL_WIDTH) / 2).max(0);
    let y = 18;

    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Compuse Status"),
            WS_POPUP | WS_BORDER,
            x,
            y,
            PILL_WIDTH,
            PILL_HEIGHT,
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

    let state = Box::new(initial_text.to_owned());
    let ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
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
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut String;
        if !state_ptr.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(state_ptr));
        }
    }
}

unsafe extern "system" fn pill_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PILL_SET_TEXT => {
            let new_ptr = lparam.0 as *mut String;
            if !new_ptr.is_null() {
                let new_text = unsafe { Box::from_raw(new_ptr) };
                let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut String;
                if let Some(current) = unsafe { state_ptr.as_mut() } {
                    *current = *new_text;
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, true);
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rect = RECT::default();
            if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                let brush = unsafe { CreateSolidBrush(BG_COLOR) };
                unsafe {
                    let _ = FillRect(hdc, &rect, brush);
                    let _ = DeleteObject(HGDIOBJ(brush.0));
                }
                let font = unsafe {
                    CreateFontW(
                        18,
                        0,
                        0,
                        0,
                        FW_SEMIBOLD.0 as i32,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        OUT_DEFAULT_PRECIS,
                        CLIP_DEFAULT_PRECIS,
                        CLEARTYPE_QUALITY,
                        u32::from(DEFAULT_PITCH.0) | u32::from(FF_SWISS.0),
                        w!("Segoe UI"),
                    )
                };
                let old_font = if !font.is_invalid() {
                    Some(unsafe { SelectObject(hdc, HGDIOBJ(font.0)) })
                } else {
                    None
                };
                unsafe {
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, TEXT_COLOR);
                }
                let state_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut String;
                if let Some(text) = unsafe { state_ptr.as_ref() } {
                    let mut wide: Vec<u16> = text.encode_utf16().collect();
                    unsafe {
                        let _ = DrawTextW(
                            hdc,
                            &mut wide,
                            &mut rect,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                }
                if let Some(old) = old_font {
                    unsafe {
                        let _ = SelectObject(hdc, old);
                        let _ = DeleteObject(HGDIOBJ(font.0));
                    }
                }
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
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
