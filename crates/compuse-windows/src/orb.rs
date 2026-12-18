#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateEllipticRgn, CreatePen, CreateSolidBrush, DeleteObject, Ellipse, EndPaint,
    GetMonitorInfoW, HGDIOBJ, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, PAINTSTRUCT, PS_SOLID, SelectObject, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_POP, TTS_ALWAYSTIP, TTTOOLINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, KillTimer, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SM_SWAPBUTTON, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PWSTR, w};

const ORB_SIZE: i32 = 64;
const TIMER_ID: usize = 1;
const FRAME_INTERVAL_MS: u32 = 16;
const WM_ORB_QUIT: u32 = WM_APP + 30;

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrbMode {
    Idle = 0,
    Listening = 1,
    Thinking = 2,
    Done = 3,
}

impl OrbMode {
    fn from_u8(val: u8) -> Self {
        match val {
            1 => Self::Listening,
            2 => Self::Thinking,
            3 => Self::Done,
            _ => Self::Idle,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrbEvent {
    Clicked,
    OpenPanel,
    Repositioned(i32, i32),
}

struct OrbShared {
    mode: AtomicU8,
    level_bits: AtomicU32,
}

struct OrbWindowState {
    shared: Arc<OrbShared>,
    events: Sender<OrbEvent>,
    phase: f32,
    level: Spring,
    last_frame: Instant,
    tooltip: Option<HWND>,
    drag: Option<OrbDrag>,
    movable: bool,
}

#[derive(Default)]
struct Spring {
    value: f32,
    velocity: f32,
}

impl Spring {
    fn step(&mut self, target: f32, seconds: f32) {
        let displacement = self.value - target;
        let slope = self.velocity + 20.0 * displacement;
        let decay = (-20.0 * seconds).exp();
        self.value = target + (displacement + slope * seconds) * decay;
        self.velocity = (self.velocity - 20.0 * slope * seconds) * decay;
    }
}

fn create_tooltip(hwnd: HWND, movable: bool) -> Option<HWND> {
    let tooltip = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            TOOLTIPS_CLASSW,
            w!(""),
            WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP),
            0,
            0,
            0,
            0,
            Some(hwnd),
            None,
            None,
            None,
        )
    }
    .ok()?;
    let label = if movable {
        w!("Compuse Voice Orb • Click to speak, drag to move, right-click for the panel")
    } else {
        w!("Compuse Voice Orb")
    };
    let tool = TTTOOLINFOW {
        cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
        uFlags: TTF_IDISHWND | TTF_SUBCLASS,
        hwnd,
        uId: hwnd.0 as usize,
        lpszText: PWSTR(label.as_ptr().cast_mut()),
        ..Default::default()
    };
    unsafe {
        if SendMessageW(
            tooltip,
            TTM_ADDTOOLW,
            None,
            Some(LPARAM(&raw const tool as isize)),
        )
        .0 == 0
        {
            let _ = DestroyWindow(tooltip);
            return None;
        }
    }
    Some(tooltip)
}

struct OrbDrag {
    cursor: (i32, i32),
    origin: (i32, i32),
    moved: bool,
}

fn primary_mouse_button(swapped: bool) -> i32 {
    i32::from(if swapped { VK_RBUTTON.0 } else { VK_LBUTTON.0 })
}

impl OrbDrag {
    fn position(&mut self, cursor: (i32, i32)) -> Option<(i32, i32)> {
        let dx = cursor.0.saturating_sub(self.cursor.0);
        let dy = cursor.1.saturating_sub(self.cursor.1);
        self.moved |= dx.unsigned_abs().max(dy.unsigned_abs()) >= 4;
        self.moved.then(|| {
            (
                self.origin.0.saturating_add(dx),
                self.origin.1.saturating_add(dy),
            )
        })
    }
}

fn clamp_to_work_area((x, y): (i32, i32), work: RECT) -> (i32, i32) {
    (
        x.clamp(
            work.left,
            work.right.saturating_sub(ORB_SIZE).max(work.left),
        ),
        y.clamp(work.top, work.bottom.saturating_sub(ORB_SIZE).max(work.top)),
    )
}

fn visible_position(position: (i32, i32), monitor_point: (i32, i32)) -> (i32, i32) {
    let monitor = unsafe {
        MonitorFromPoint(
            POINT {
                x: monitor_point.0,
                y: monitor_point.1,
            },
            MONITOR_DEFAULTTONEAREST,
        )
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        clamp_to_work_area(position, info.rcWork)
    } else {
        position
    }
}

fn update_drag(hwnd: HWND, state: &mut OrbWindowState, released: bool) {
    let Some(drag) = &mut state.drag else { return };
    if let Some(cursor) = crate::desktop::cursor_position()
        && let Some(position) = drag.position(cursor)
    {
        let (x, y) = visible_position(position, cursor);
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            )
        };
    }
    if released && let Some(drag) = state.drag.take() {
        let event = if drag.moved {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
                return;
            }
            OrbEvent::Repositioned(rect.left, rect.top)
        } else {
            OrbEvent::Clicked
        };
        let _ = state.events.send(event);
    }
}

pub struct VoiceOrb {
    hwnd: usize,
    shared: Arc<OrbShared>,
    thread: Option<JoinHandle<()>>,
}

impl VoiceOrb {
    pub fn start(
        position: Option<(i32, i32)>,
        movable: bool,
    ) -> io::Result<(Self, Receiver<OrbEvent>)> {
        let shared = Arc::new(OrbShared {
            mode: AtomicU8::new(OrbMode::Idle as u8),
            level_bits: AtomicU32::new(0.0f32.to_bits()),
        });
        let (events_tx, events_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<io::Result<usize>>();
        let shared_bg = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("compuse-orb".to_owned())
            .spawn(move || run_orb_loop(shared_bg, events_tx, ready_tx, position, movable))?;
        let hwnd = ready_rx
            .recv()
            .map_err(|_| io::Error::other("orb thread exited before ready"))??;
        Ok((
            Self {
                hwnd,
                shared,
                thread: Some(thread),
            },
            events_rx,
        ))
    }

    pub fn set_mode(&self, mode: OrbMode) {
        self.shared.mode.store(mode as u8, Ordering::Relaxed);
    }

    pub fn set_level(&self, normalized_level: f32) {
        let clamped = normalized_level.clamp(0.0, 1.0);
        self.shared
            .level_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if self.hwnd != 0 {
            let hwnd = HWND(self.hwnd as *mut c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_ORB_QUIT, WPARAM(0), LPARAM(0));
            }
            self.hwnd = 0;
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for VoiceOrb {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn rms_to_orb_level(rms: f32) -> f32 {
    ((rms - 150.0).max(0.0) / 3500.0).clamp(0.0, 1.0)
}

fn run_orb_loop(
    shared: Arc<OrbShared>,
    events: Sender<OrbEvent>,
    ready: Sender<io::Result<usize>>,
    position: Option<(i32, i32)>,
    movable: bool,
) {
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(error) => {
            let _ = ready.send(Err(io::Error::other(error.to_string())));
            return;
        }
    };
    let class_name = w!("CompuseVoiceOrb");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(orb_window_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = (screen_w - ORB_SIZE - 26).max(0);
    let y = (screen_h - ORB_SIZE - 68).max(20);
    let (x, y) = position.map_or((x, y), |(x, y)| {
        visible_position(
            (x, y),
            (
                x.saturating_add(ORB_SIZE / 2),
                y.saturating_add(ORB_SIZE / 2),
            ),
        )
    });

    let hwnd = match unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Compuse Orb"),
            WS_POPUP,
            x,
            y,
            ORB_SIZE,
            ORB_SIZE,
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

    let rgn = unsafe { CreateEllipticRgn(0, 0, ORB_SIZE + 1, ORB_SIZE + 1) };
    if !rgn.is_invalid() {
        unsafe {
            let _ = SetWindowRgn(hwnd, Some(rgn), true);
        }
    }

    let state = Box::new(OrbWindowState {
        shared,
        events,
        phase: 0.0,
        level: Spring::default(),
        last_frame: Instant::now(),
        tooltip: create_tooltip(hwnd, movable),
        drag: None,
        movable,
    });
    let state_ptr = Box::into_raw(state);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(Some(hwnd), TIMER_ID, FRAME_INTERVAL_MS, None);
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
        let _ = KillTimer(Some(hwnd), TIMER_ID);
        drop(Box::from_raw(state_ptr));
    }
}

fn palette(mode: OrbMode) -> (COLORREF, COLORREF, COLORREF) {
    match mode {
        OrbMode::Idle => (
            COLORREF(0x0024_1914),
            COLORREF(0x00C8_6428),
            COLORREF(0x00F6_B26B),
        ),
        OrbMode::Listening => (
            COLORREF(0x002A_220E),
            COLORREF(0x00EE_D322),
            COLORREF(0x00FF_F499),
        ),
        OrbMode::Thinking => (
            COLORREF(0x002E_1626),
            COLORREF(0x00EC_4899),
            COLORREF(0x00F9_A8D4),
        ),
        OrbMode::Done => (
            COLORREF(0x001B_2A14),
            COLORREF(0x0081_B910),
            COLORREF(0x00A7_F3D0),
        ),
    }
}

unsafe extern "system" fn orb_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut OrbWindowState;
    match msg {
        WM_TIMER => {
            if let Some(state) = unsafe { ptr.as_mut() } {
                if state.drag.is_some() {
                    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
                    let released = unsafe { GetAsyncKeyState(primary_mouse_button(swapped)) } >= 0;
                    update_drag(hwnd, state, released);
                }
                let target = f32::from_bits(state.shared.level_bits.load(Ordering::Relaxed));
                let now = Instant::now();
                let elapsed = now.duration_since(state.last_frame).as_secs_f32();
                state.last_frame = now;
                state.level.step(target, elapsed.min(0.1));
                let mode = OrbMode::from_u8(state.shared.mode.load(Ordering::Relaxed));
                let step = match mode {
                    OrbMode::Idle => 0.06,
                    OrbMode::Listening => 0.18,
                    OrbMode::Thinking => 0.22,
                    OrbMode::Done => 0.10,
                };
                state.phase = (state.phase + step * elapsed / 0.033) % std::f32::consts::TAU;
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let (mode, phase, level) = if let Some(state) = unsafe { ptr.as_ref() } {
                (
                    OrbMode::from_u8(state.shared.mode.load(Ordering::Relaxed)),
                    state.phase,
                    state.level.value.clamp(0.0, 1.0),
                )
            } else {
                (OrbMode::Idle, 0.0, 0.0)
            };
            let (outer_bg, mid_ring, core_glow) = palette(mode);
            let breathe = (phase.sin() * 0.5 + 0.5) * 4.0;
            let amp = (level * 12.0).min(12.0);
            let mid_inset = (10.0 - breathe * 0.6 - amp * 0.5).clamp(3.0, 14.0) as i32;
            let core_inset = (20.0 - breathe * 0.4 - amp * 0.4).clamp(10.0, 23.0) as i32;

            unsafe {
                let draw_circle = |inset: i32, fill: COLORREF, border: COLORREF| {
                    let brush = CreateSolidBrush(fill);
                    let pen = CreatePen(PS_SOLID, 2, border);
                    let ob = SelectObject(hdc, HGDIOBJ(brush.0));
                    let op = SelectObject(hdc, HGDIOBJ(pen.0));
                    let _ = Ellipse(hdc, inset, inset, ORB_SIZE - inset, ORB_SIZE - inset);
                    let _ = SelectObject(hdc, ob);
                    let _ = SelectObject(hdc, op);
                    let _ = DeleteObject(HGDIOBJ(brush.0));
                    let _ = DeleteObject(HGDIOBJ(pen.0));
                };
                draw_circle(0, outer_bg, mid_ring);
                draw_circle(mid_inset, mid_ring, core_glow);
                draw_circle(core_inset, core_glow, core_glow);
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if let Some(state) = unsafe { ptr.as_mut() }
                && state.movable
                && let Some(cursor) = crate::desktop::cursor_position()
            {
                let mut rect = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
                    if let Some(tooltip) = state.tooltip {
                        unsafe {
                            let _ = SendMessageW(tooltip, TTM_POP, None, None);
                        }
                    }
                    state.drag = Some(OrbDrag {
                        cursor,
                        origin: (rect.left, rect.top),
                        moved: false,
                    });
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(state) = unsafe { ptr.as_mut() } {
                if state.movable {
                    update_drag(hwnd, state, true);
                } else {
                    let _ = state.events.send(OrbEvent::Clicked);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(state) = unsafe { ptr.as_ref() } {
                let _ = state.events.send(OrbEvent::OpenPanel);
            }
            LRESULT(0)
        }
        WM_ORB_QUIT | WM_CLOSE => {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_and_is_independent_of_frame_partition() {
        let mut spring = Spring::default();
        let mut single_frame = Spring::default();
        single_frame.step(1.0, 0.16);
        for _ in 0..10 {
            spring.step(1.0, 0.016);
        }
        assert!((spring.value - single_frame.value).abs() < 0.00001);
        assert!(spring.value > 0.5 && spring.value < 1.0);
        spring.step(1.0, 1.0);
        assert!((spring.value - 1.0).abs() < 0.00001);
    }

    #[test]
    fn primary_mouse_button_uses_physical_right_when_swapped() {
        assert_eq!(primary_mouse_button(false), i32::from(VK_LBUTTON.0));
        assert_eq!(primary_mouse_button(true), i32::from(VK_RBUTTON.0));
    }

    #[test]
    fn drag_distinguishes_click_jitter_and_preserves_pointer_offset() {
        let mut drag = OrbDrag {
            cursor: (101, 200),
            origin: (90, 180),
            moved: false,
        };
        assert_eq!(drag.position((104, 198)), None);
        assert_eq!(drag.position((50, 240)), Some((39, 220)));
        assert_eq!(drag.position((101, 200)), Some((90, 180)));
    }

    #[test]
    fn orb_remains_inside_negative_coordinate_work_area() {
        let work = RECT {
            left: -1920,
            top: 20,
            right: 0,
            bottom: 1080,
        };
        assert_eq!(clamp_to_work_area((-2000, 1050), work), (-1920, 1016));
        assert_eq!(clamp_to_work_area((-5, 5), work), (-64, 20));
    }
}
