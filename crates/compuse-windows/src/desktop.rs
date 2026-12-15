#![allow(unsafe_code)]

use std::ffi::c_void;
use std::path::Path;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow,
    GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, LSFW_LOCK,
    LSFW_UNLOCK, LockSetForegroundWindow, SW_RESTORE, SetCursorPos, SetForegroundWindow,
    ShowWindow, WINDOWPLACEMENT, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopWindow {
    pub hwnd: isize,
    pub process_id: u32,
    pub image_name: String,
    pub title: String,
    pub is_foreground: bool,
    pub is_minimized: bool,
}

struct EnumContext {
    foreground: HWND,
    own_pid: u32,
    windows: Vec<DesktopWindow>,
}

pub fn list_windows() -> Vec<DesktopWindow> {
    let foreground = unsafe { GetForegroundWindow() };
    let mut ctx = EnumContext {
        foreground,
        own_pid: std::process::id(),
        windows: Vec::new(),
    };
    let ptr = (&mut ctx as *mut EnumContext) as isize;
    unsafe {
        let _ = EnumWindows(Some(enum_window_proc), LPARAM(ptr));
    }
    ctx.windows
}

pub fn find_window(query: &str) -> Option<DesktopWindow> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let windows = list_windows();
    let mut best: Option<(u8, DesktopWindow)> = None;
    for win in windows {
        let img = win.image_name.to_lowercase();
        let stem = img.strip_suffix(".exe").unwrap_or(&img);
        let title = win.title.to_lowercase();
        let score = if img == needle || stem == needle {
            if win.is_foreground {
                5
            } else if !win.is_minimized {
                4
            } else {
                3
            }
        } else if title.contains(&needle) {
            if win.is_foreground { 2 } else { 1 }
        } else {
            0
        };
        if score > 0
            && best
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, win));
        }
    }
    best.map(|(_, win)| win)
}

pub fn activate_window(hwnd_raw: isize) -> bool {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return false;
    }
    if unsafe { IsIconic(hwnd) }.as_bool() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
    }
    if unsafe { GetForegroundWindow() } == hwnd {
        return true;
    }
    nudge_mouse();
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
    if !wait_foreground(hwnd) {
        let fg = unsafe { GetForegroundWindow() };
        let fg_thread = unsafe { GetWindowThreadProcessId(fg, None) };
        let own_thread = unsafe { GetCurrentThreadId() };
        if fg_thread != 0 && fg_thread != own_thread {
            unsafe {
                let _ = AttachThreadInput(own_thread, fg_thread, true);
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
                let _ = AttachThreadInput(own_thread, fg_thread, false);
            }
        }
    }
    wait_foreground(hwnd)
}

pub fn lock_foreground(locked: bool) -> bool {
    if locked {
        nudge_mouse();
    }
    unsafe { LockSetForegroundWindow(if locked { LSFW_LOCK } else { LSFW_UNLOCK }) }.is_ok()
}

pub fn click_screen_point(x: i32, y: i32) -> bool {
    if unsafe { SetCursorPos(x, y) }.is_err() {
        return false;
    }
    let down = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: MOUSEEVENTF_LEFTDOWN,
                ..Default::default()
            },
        },
    };
    let up = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: MOUSEEVENTF_LEFTUP,
                ..Default::default()
            },
        },
    };
    let sent = unsafe { SendInput(&[down, up], i32::try_from(size_of::<INPUT>()).unwrap_or(0)) };
    sent == 2
}

fn nudge_mouse() {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        let _ = SendInput(&[input], i32::try_from(size_of::<INPUT>()).unwrap_or(0));
    }
}

fn wait_foreground(hwnd: HWND) -> bool {
    for _ in 0..20 {
        if unsafe { GetForegroundWindow() } == hwnd {
            return true;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let current = unsafe { GetForegroundWindow() };
    current == hwnd
}

unsafe extern "system" fn enum_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam.0 as *mut EnumContext) };
    if let Some(window) = describe_window(hwnd, ctx.foreground, ctx.own_pid) {
        ctx.windows.push(window);
    }
    BOOL(1)
}

fn describe_window(hwnd: HWND, foreground: HWND, own_pid: u32) -> Option<DesktopWindow> {
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    if unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|owner| !owner.0.is_null()) {
        return None;
    }
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return None;
    }
    let mut cloaked: u32 = 0;
    let cloaked_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            u32::try_from(size_of::<u32>()).unwrap_or(4),
        )
    }
    .is_ok();
    if cloaked_ok && cloaked != 0 {
        return None;
    }

    let title = window_title(hwnd);
    if title.is_empty() {
        return None;
    }

    let is_minimized = unsafe { IsIconic(hwnd) }.as_bool();
    let rect = if is_minimized {
        let mut placement = WINDOWPLACEMENT {
            length: u32::try_from(size_of::<WINDOWPLACEMENT>()).unwrap_or(0),
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut placement) }.is_err() {
            return None;
        }
        placement.rcNormalPosition
    } else {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return None;
        }
        rect
    };
    if (rect.right - rect.left) < 40 || (rect.bottom - rect.top) < 40 {
        return None;
    }

    let (process_id, image_name) = resolve_identity(hwnd)?;
    if process_id == 0 || process_id == own_pid || image_name.is_empty() {
        return None;
    }

    Some(DesktopWindow {
        hwnd: hwnd.0 as isize,
        process_id,
        image_name,
        title,
        is_foreground: hwnd == foreground,
        is_minimized,
    })
}

fn resolve_identity(hwnd: HWND) -> Option<(u32, String)> {
    let mut pid: u32 = 0;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    let mut image = process_image_name(pid).unwrap_or_default();
    if image.eq_ignore_ascii_case("applicationframehost.exe") {
        struct ChildSearch {
            host_pid: u32,
            child_pid: u32,
        }
        unsafe extern "system" fn child_proc(child: HWND, lparam: LPARAM) -> BOOL {
            let search = unsafe { &mut *(lparam.0 as *mut ChildSearch) };
            let mut candidate: u32 = 0;
            unsafe {
                let _ = GetWindowThreadProcessId(child, Some(&mut candidate));
            }
            if candidate != 0 && candidate != search.host_pid {
                search.child_pid = candidate;
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut search = ChildSearch {
            host_pid: pid,
            child_pid: 0,
        };
        let ptr = (&mut search as *mut ChildSearch) as isize;
        unsafe {
            let _ = EnumChildWindows(Some(hwnd), Some(child_proc), LPARAM(ptr));
        }
        if search.child_pid != 0
            && let Some(child_image) = process_image_name(search.child_pid)
        {
            pid = search.child_pid;
            image = child_image;
        }
    }
    Some((pid, image))
}

fn process_image_name(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = u32::try_from(buf.len()).unwrap_or(1024);
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(handle);
    }
    if !ok || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..usize::try_from(len).unwrap_or(0)]);
    let file_name = Path::new(&full)
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())?;
    Some(file_name)
}

fn window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let cap = usize::try_from(len).unwrap_or(0) + 1;
    let mut buf = vec![0u16; cap];
    let written = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if written <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..usize::try_from(written).unwrap_or(0)])
}
