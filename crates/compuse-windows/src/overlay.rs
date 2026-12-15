#![allow(unsafe_code)]

use std::io;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetStockObject,
    HGDIOBJ, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, Rectangle, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    KillTimer, LWA_COLORKEY, MSG, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE,
    SetLayeredWindowAttributes, SetTimer, ShowWindow, TranslateMessage, WM_DESTROY, WM_PAINT,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

const KEY_COLOR: COLORREF = COLORREF(0x0001_0101);
const BORDER_COLOR: COLORREF = COLORREF(0x00FF_D400);
const BORDER_PAD: i32 = 6;
const TIMER_ID: usize = 1;

pub fn highlight_rect(x: i32, y: i32, width: i32, height: i32, duration_ms: u64) -> io::Result<()> {
    if width <= 0 || height <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "highlight bounds must be positive",
        ));
    }
    let hinstance =
        unsafe { GetModuleHandleW(None) }.map_err(|error| io::Error::other(error.to_string()))?;
    let class_name = w!("CompuseHighlightOverlay");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(overlay_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let left = x.saturating_sub(BORDER_PAD);
    let top = y.saturating_sub(BORDER_PAD);
    let w = width.saturating_add(BORDER_PAD * 2);
    let h = height.saturating_add(BORDER_PAD * 2);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Compuse Highlight"),
            WS_POPUP,
            left,
            top,
            w,
            h,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    }
    .map_err(|error| io::Error::other(error.to_string()))?;

    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, KEY_COLOR, 255, LWA_COLORKEY);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let timeout = u32::try_from(duration_ms.clamp(250, 15_000)).unwrap_or(3500);
        let _ = SetTimer(Some(hwnd), TIMER_ID, timeout, None);
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rect = RECT::default();
            if unsafe { GetClientRect(hwnd, &mut rect) }.is_ok() {
                let key_brush = unsafe { CreateSolidBrush(KEY_COLOR) };
                unsafe {
                    let _ = FillRect(hdc, &rect, key_brush);
                    let _ = DeleteObject(HGDIOBJ(key_brush.0));
                }
                let pen = unsafe { CreatePen(PS_SOLID, 5, BORDER_COLOR) };
                let null_brush = unsafe { GetStockObject(NULL_BRUSH) };
                let old_pen = unsafe { SelectObject(hdc, HGDIOBJ(pen.0)) };
                let old_brush = unsafe { SelectObject(hdc, null_brush) };
                unsafe {
                    let _ = Rectangle(hdc, 2, 2, rect.right - 2, rect.bottom - 2);
                    let _ = SelectObject(hdc, old_pen);
                    let _ = SelectObject(hdc, old_brush);
                    let _ = DeleteObject(HGDIOBJ(pen.0));
                }
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_ID);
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
