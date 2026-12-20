#![allow(unsafe_code)]

use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::thread;
use std::time::Duration;

static AGENT_CURSOR_SUPPRESS: AtomicBool = AtomicBool::new(false);
static HAS_EXPECTED_CURSOR: AtomicBool = AtomicBool::new(false);
static EXPECTED_CURSOR_X: AtomicI32 = AtomicI32::new(0);
static EXPECTED_CURSOR_Y: AtomicI32 = AtomicI32::new(0);

pub fn reset_mouse_yield_origin() {
    AGENT_CURSOR_SUPPRESS.store(false, Ordering::SeqCst);
    HAS_EXPECTED_CURSOR.store(false, Ordering::SeqCst);
}

use windows::Win32::Foundation::{COLORREF, CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_RETURN,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetCursorPos,
    GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IDYES, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, LSFW_LOCK, LSFW_UNLOCK, LWA_ALPHA, LockSetForegroundWindow,
    MB_ICONWARNING, MB_SYSTEMMODAL, MB_TOPMOST, MB_YESNO, MessageBoxW, SPI_GETWORKAREA, SW_RESTORE,
    SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOZORDER, SWP_SHOWWINDOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursorPos, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW,
    WINDOWPLACEMENT, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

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
    AGENT_CURSOR_SUPPRESS.store(true, Ordering::SeqCst);
    EXPECTED_CURSOR_X.store(x, Ordering::SeqCst);
    EXPECTED_CURSOR_Y.store(y, Ordering::SeqCst);
    HAS_EXPECTED_CURSOR.store(true, Ordering::SeqCst);
    if unsafe { SetCursorPos(x, y) }.is_err() {
        AGENT_CURSOR_SUPPRESS.store(false, Ordering::SeqCst);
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
    AGENT_CURSOR_SUPPRESS.store(false, Ordering::SeqCst);
    sent == 2
}

pub fn window_rect(hwnd_raw: isize) -> Option<(i32, i32, i32, i32)> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    (width > 0 && height > 0).then_some((rect.left, rect.top, width, height))
}

const BLOCKED_APPS: [&str; 8] = [
    "1password",
    "keepass",
    "bitwarden",
    "regedit",
    "credentialuibroker",
    "consent",
    "lockapp",
    "sechealthui",
];

fn is_blocked_app(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    BLOCKED_APPS.iter().any(|blocked| lower.contains(blocked))
}

fn is_safe_exe_name(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    lower.ends_with(".exe")
        && lower.len() > 4
        && !is_blocked_app(&lower)
        && lower
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn resolve_app_mapping(app_query: &str) -> Option<(&'static str, &'static str)> {
    match app_query.trim().to_lowercase().as_str() {
        "vscode" | "vs code" | "code" | "visual studio code" | "code.exe" => {
            Some(("code.exe", "code"))
        }
        "cursor" | "cursor.exe" => Some(("cursor.exe", "cursor")),
        "chrome" | "google chrome" | "browser" | "chrome.exe" => Some(("chrome.exe", "chrome.exe")),
        "edge" | "microsoft edge" | "msedge.exe" => Some(("msedge.exe", "msedge.exe")),
        "notepad" | "notepad.exe" => Some(("notepad.exe", "notepad.exe")),
        "calculator" | "calc" | "calculatorapp.exe" | "calc.exe" => {
            Some(("calculatorapp.exe", "calc.exe"))
        }
        "explorer" | "file explorer" | "files" | "explorer.exe" => {
            Some(("explorer.exe", "explorer.exe"))
        }
        "spotify" | "spotify.exe" => Some(("spotify.exe", "spotify:")),
        "settings" | "systemsettings.exe" => Some(("systemsettings.exe", "ms-settings:")),
        "antigravity" | "antigravity.exe" => Some(("antigravity.exe", "")),
        "whatsapp" | "whatsapp.root.exe" => Some(("whatsapp.root.exe", "")),
        _ => None,
    }
}

pub fn primary_work_area() -> Option<(i32, i32, i32, i32)> {
    let mut rect = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()?;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    (width > 0 && height > 0).then_some((rect.left, rect.top, width, height))
}

pub fn arrange_window_fraction(
    hwnd_raw: isize,
    x_pct: f32,
    y_pct: f32,
    w_pct: f32,
    h_pct: f32,
) -> bool {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return false;
    }
    let Some((area_x, area_y, area_w, area_h)) = primary_work_area() else {
        return false;
    };
    let x = if x_pct.is_finite() { x_pct } else { 0.0 }.clamp(0.0, 0.95);
    let y = if y_pct.is_finite() { y_pct } else { 0.0 }.clamp(0.0, 0.95);
    let w = if w_pct.is_finite() { w_pct } else { 0.5 }.clamp(0.1, 1.0);
    let h = if h_pct.is_finite() { h_pct } else { 1.0 }.clamp(0.1, 1.0);

    if unsafe { IsIconic(hwnd) }.as_bool() || unsafe { IsZoomed(hwnd) }.as_bool() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        thread::sleep(Duration::from_millis(60));
    }

    let target_left = area_x + (area_w as f32 * x).round() as i32;
    let target_top = area_y + (area_h as f32 * y).round() as i32;
    let target_right = area_x + (area_w as f32 * (x + w).min(1.0)).round() as i32;
    let target_bottom = area_y + (area_h as f32 * (y + h).min(1.0)).round() as i32;
    let target_w = (target_right - target_left).max(100);
    let target_h = (target_bottom - target_top).max(100);

    let mut win_rect = RECT::default();
    let mut frame_rect = RECT::default();
    let (pad_left, pad_top, pad_right, pad_bottom) =
        if unsafe { GetWindowRect(hwnd, &mut win_rect) }.is_ok()
            && unsafe {
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&mut frame_rect as *mut RECT).cast(),
                    u32::try_from(size_of::<RECT>()).unwrap_or(16),
                )
            }
            .is_ok()
        {
            (
                (frame_rect.left - win_rect.left).clamp(0, 48),
                (frame_rect.top - win_rect.top).clamp(0, 48),
                (win_rect.right - frame_rect.right).clamp(0, 48),
                (win_rect.bottom - frame_rect.bottom).clamp(0, 48),
            )
        } else {
            (0, 0, 0, 0)
        };

    let left = target_left - pad_left;
    let top = target_top - pad_top;
    let width = target_w + pad_left + pad_right;
    let height = target_h + pad_top + pad_bottom;

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            left,
            top,
            width,
            height,
            SWP_NOZORDER | SWP_SHOWWINDOW,
        )
    }
    .is_ok()
}

pub fn launch_app_and_find(app_query: &str, timeout_ms: u64) -> Option<DesktopWindow> {
    let trimmed = app_query.trim();
    if trimmed.is_empty() || is_blocked_app(trimmed) {
        return None;
    }
    let (image_name, launch_target) = match resolve_app_mapping(trimmed) {
        Some(mapped) => mapped,
        None => {
            if is_safe_exe_name(trimmed) {
                return find_window(trimmed);
            }
            return None;
        }
    };
    if let Some(existing) = find_window(image_name) {
        return Some(existing);
    }
    if launch_target.is_empty() {
        return None;
    }
    let target_w: Vec<u16> = launch_target
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let res = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(target_w.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return None;
    }
    let budget = Duration::from_millis(timeout_ms.clamp(500, 8000));
    let start = std::time::Instant::now();
    while start.elapsed() < budget {
        thread::sleep(Duration::from_millis(250));
        if let Some(win) = find_window(image_name) {
            return Some(win);
        }
    }
    None
}

pub fn drag_screen_points(from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> bool {
    AGENT_CURSOR_SUPPRESS.store(true, Ordering::SeqCst);
    EXPECTED_CURSOR_X.store(to_x, Ordering::SeqCst);
    EXPECTED_CURSOR_Y.store(to_y, Ordering::SeqCst);
    HAS_EXPECTED_CURSOR.store(true, Ordering::SeqCst);
    if unsafe { SetCursorPos(from_x, from_y) }.is_err() {
        AGENT_CURSOR_SUPPRESS.store(false, Ordering::SeqCst);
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
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    if unsafe { SendInput(&[down], size) } != 1 {
        AGENT_CURSOR_SUPPRESS.store(false, Ordering::SeqCst);
        return false;
    }
    for step in 1..=8 {
        let x = from_x + ((to_x - from_x) * step) / 8;
        let y = from_y + ((to_y - from_y) * step) / 8;
        let _ = unsafe { SetCursorPos(x, y) };
        thread::sleep(Duration::from_millis(12));
    }
    let sent = unsafe { SendInput(&[up], size) };
    AGENT_CURSOR_SUPPRESS.store(false, Ordering::SeqCst);
    sent == 1
}

pub fn type_focused_unicode(text: &str) -> bool {
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    let key_input = |vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let mut events = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            events.push(key_input(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)));
            events.push(key_input(VK_RETURN, 0, KEYEVENTF_KEYUP));
        } else {
            let mut units = [0u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                events.push(key_input(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE));
                events.push(key_input(
                    VIRTUAL_KEY(0),
                    *unit,
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                ));
            }
        }
    }
    if events.is_empty() {
        return true;
    }
    let sent = unsafe { SendInput(&events, size) };
    sent as usize == events.len()
}

pub fn replace_focused_with_unicode(text: &str) -> bool {
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    let key_input = |vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let select_all = [
        key_input(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)),
        key_input(VIRTUAL_KEY(0x41), 0, KEYBD_EVENT_FLAGS(0)),
        key_input(VIRTUAL_KEY(0x41), 0, KEYEVENTF_KEYUP),
        key_input(VK_CONTROL, 0, KEYEVENTF_KEYUP),
    ];
    let _ = unsafe { SendInput(&select_all, size) };
    thread::sleep(Duration::from_millis(20));

    let mut events = Vec::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            events.push(key_input(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)));
            events.push(key_input(VK_RETURN, 0, KEYEVENTF_KEYUP));
        } else {
            let mut units = [0u16; 2];
            for unit in ch.encode_utf16(&mut units) {
                events.push(key_input(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE));
                events.push(key_input(
                    VIRTUAL_KEY(0),
                    *unit,
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                ));
            }
        }
    }
    if events.is_empty() {
        return true;
    }
    let sent = unsafe { SendInput(&events, size) };
    sent as usize == events.len()
}

pub fn cursor_position() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok().map(|()| (pt.x, pt.y))
}

pub fn mouse_moved_far(origin: (i32, i32), threshold_px: i32) -> bool {
    if AGENT_CURSOR_SUPPRESS.load(Ordering::SeqCst) {
        return false;
    }
    let Some((x, y)) = cursor_position() else {
        return false;
    };
    let (base_x, base_y) = if HAS_EXPECTED_CURSOR.load(Ordering::SeqCst) {
        (
            EXPECTED_CURSOR_X.load(Ordering::SeqCst),
            EXPECTED_CURSOR_Y.load(Ordering::SeqCst),
        )
    } else {
        origin
    };
    let dx = (x - base_x).abs();
    let dy = (y - base_y).abs();
    dx > threshold_px || dy > threshold_px
}

pub fn confirm_dialog(title: &str, message: &str) -> bool {
    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let msg_w: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        MessageBoxW(
            None,
            PCWSTR(msg_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_TOPMOST | MB_SYSTEMMODAL,
        )
    };
    result == IDYES
}

pub fn open_url_in_default_browser(url: &str) -> bool {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return false;
    }
    let url_w: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(url_w.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    (res.0 as isize) > 32
}

pub struct BackgroundSession {
    target_hwnd: HWND,
    prior_foreground: HWND,
    prior_cursor: Option<(i32, i32)>,
    was_minimized: bool,
    ghosted: bool,
    prior_ex_style: isize,
    foreground_locked: bool,
}

impl BackgroundSession {
    pub fn enter(hwnd_raw: isize) -> Self {
        Self::enter_with_lock(hwnd_raw, true)
    }

    pub fn enter_for_child(hwnd_raw: isize) -> Self {
        Self::enter_with_lock(hwnd_raw, false)
    }

    fn enter_with_lock(hwnd_raw: isize, lock: bool) -> Self {
        let target_hwnd = HWND(hwnd_raw as *mut c_void);
        let prior_foreground = unsafe { GetForegroundWindow() };
        let prior_cursor = cursor_position();
        let was_minimized = unsafe { IsIconic(target_hwnd) }.as_bool();
        let mut ghosted = false;
        let mut prior_ex_style = 0isize;

        let foreground_locked = lock && lock_foreground(true);
        if was_minimized {
            prior_ex_style = unsafe { GetWindowLongPtrW(target_hwnd, GWL_EXSTYLE) };
            let layered_bits = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
            if (prior_ex_style & (WS_EX_LAYERED.0 as isize)) == 0 {
                unsafe {
                    SetWindowLongPtrW(target_hwnd, GWL_EXSTYLE, prior_ex_style | layered_bits);
                    let _ = SetLayeredWindowAttributes(target_hwnd, COLORREF(0), 0, LWA_ALPHA);
                    let _ = ShowWindow(target_hwnd, SW_SHOWNOACTIVATE);
                }
                ghosted = true;
                thread::sleep(Duration::from_millis(200));
            }
        }

        Self {
            target_hwnd,
            prior_foreground,
            prior_cursor,
            was_minimized,
            ghosted,
            prior_ex_style,
            foreground_locked,
        }
    }
}

impl Drop for BackgroundSession {
    fn drop(&mut self) {
        if self.ghosted && unsafe { IsWindow(Some(self.target_hwnd)) }.as_bool() {
            unsafe {
                if self.was_minimized && !IsIconic(self.target_hwnd).as_bool() {
                    let _ = ShowWindow(self.target_hwnd, SW_SHOWMINNOACTIVE);
                }
                SetWindowLongPtrW(self.target_hwnd, GWL_EXSTYLE, self.prior_ex_style);
            }
        }
        if self.foreground_locked {
            let _ = lock_foreground(false);
        }
        if let Some((x, y)) = self.prior_cursor {
            unsafe {
                let _ = SetCursorPos(x, y);
            }
        }
        if !self.prior_foreground.0.is_null()
            && unsafe { IsWindow(Some(self.prior_foreground)) }.as_bool()
            && unsafe { GetForegroundWindow() } != self.prior_foreground
        {
            let _ = activate_window(self.prior_foreground.0 as isize);
        }
    }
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

pub(crate) fn resolve_identity(hwnd: HWND) -> Option<(u32, String)> {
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
