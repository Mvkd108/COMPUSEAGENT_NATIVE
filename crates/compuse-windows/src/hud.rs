#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
    DeleteObject, FF_SWISS, FW_NORMAL, HGDIOBJ, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, MSG, PostQuitMessage, RegisterClassW, SM_CXSCREEN,
    SM_CYSCREEN, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    TranslateMessage, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_SETFONT, WNDCLASSW, WNDPROC, WS_BORDER,
    WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{PCWSTR, w};

const HUD_WIDTH: i32 = 640;
const HUD_HEIGHT: i32 = 52;
const EDIT_PADDING_X: i32 = 14;
const EDIT_PADDING_Y: i32 = 12;

struct HudState {
    edit: HWND,
    submitted: Option<String>,
    orig_edit_proc: WNDPROC,
}

pub fn parse_command(input: &str) -> Option<(Option<String>, String)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((left, right)) = trimmed.split_once(':') {
        let app = left.trim();
        let task = right.trim();
        if !app.is_empty()
            && !task.is_empty()
            && !app.contains(' ')
            && app
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Some((Some(app.to_owned()), task.to_owned()));
        }
    }
    Some((None, trimmed.to_owned()))
}

pub fn prompt_command(title: &str) -> io::Result<Option<String>> {
    prompt_input(title, false)
}

pub fn prompt_secret(title: &str) -> io::Result<Option<String>> {
    prompt_input(title, true)
}

fn prompt_input(title: &str, masked: bool) -> io::Result<Option<String>> {
    let hinstance =
        unsafe { GetModuleHandleW(None) }.map_err(|error| io::Error::other(error.to_string()))?;
    let class_name = w!("CompuseCommandHud");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(hud_window_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = ((screen_w - HUD_WIDTH) / 2).max(0);
    let y = (screen_h / 4).max(40);

    let title_wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            PCWSTR(title_wide.as_ptr()),
            WS_POPUP | WS_BORDER | WS_VISIBLE,
            x,
            y,
            HUD_WIDTH,
            HUD_HEIGHT,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    }
    .map_err(|error| io::Error::other(error.to_string()))?;

    let edit_style = WS_CHILD
        | WS_VISIBLE
        | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
            (ES_AUTOHSCROLL as u32) | if masked { 0x0020 } else { 0 },
        );
    let edit = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            edit_style,
            EDIT_PADDING_X,
            EDIT_PADDING_Y,
            HUD_WIDTH - (EDIT_PADDING_X * 2),
            HUD_HEIGHT - (EDIT_PADDING_Y * 2),
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        )
    }
    .map_err(|error| {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        io::Error::other(error.to_string())
    })?;

    let font = unsafe {
        CreateFontW(
            24,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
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
    if !font.is_invalid() {
        unsafe {
            let _ = SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    let orig_proc_raw =
        unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass_proc as *const () as isize) };
    let orig_edit_proc: WNDPROC = if orig_proc_raw == 0 {
        None
    } else {
        unsafe { std::mem::transmute::<isize, WNDPROC>(orig_proc_raw) }
    };

    let state = Box::new(HudState {
        edit,
        submitted: None,
        orig_edit_proc,
    });
    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        SetWindowLongPtrW(edit, GWLP_USERDATA, state_ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(edit));
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    if !font.is_invalid() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
    }

    let boxed = unsafe { Box::from_raw(state_ptr) };
    Ok(boxed.submitted.filter(|text| !text.trim().is_empty()))
}

unsafe extern "system" fn hud_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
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

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut HudState;
    if msg == WM_KEYDOWN {
        let vk = u16::try_from(wparam.0 & 0xffff).unwrap_or(0);
        if vk == VK_RETURN.0 {
            if let Some(state) = unsafe { ptr.as_mut() } {
                state.submitted = Some(read_edit_text(state.edit));
            }
            let parent = unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) };
            if let Ok(parent) = parent {
                unsafe {
                    let _ = DestroyWindow(parent);
                }
            }
            return LRESULT(0);
        }
        if vk == VK_ESCAPE.0 {
            let parent = unsafe { windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd) };
            if let Ok(parent) = parent {
                unsafe {
                    let _ = DestroyWindow(parent);
                }
            }
            return LRESULT(0);
        }
    }
    if let Some(state) = unsafe { ptr.as_ref() } {
        return unsafe { CallWindowProcW(state.orig_edit_proc, hwnd, msg, wparam, lparam) };
    }
    let _ = HWND(std::ptr::null_mut::<c_void>());
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn read_edit_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; usize::try_from(len).unwrap_or(0) + 1];
    let written = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if written <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..usize::try_from(written).unwrap_or(0)])
}
