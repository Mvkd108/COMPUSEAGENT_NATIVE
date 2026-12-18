#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW,
    FF_SWISS, FW_NORMAL, FW_SEMIBOLD, FillRect, HBRUSH, HDC, HGDIOBJ, InvalidateRect,
    OUT_DEFAULT_PRECIS, PS_SOLID, RoundRect, SelectObject, SetBkColor, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    BS_OWNERDRAW, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GWLP_USERDATA,
    GWLP_WNDPROC, GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, HMENU, IsWindowVisible, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_SHOW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage,
    WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY,
    WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_SETFONT, WNDCLASSW, WNDPROC, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, w};

const PANEL_WIDTH: i32 = 468;
const PANEL_HEIGHT: i32 = 612;
const MARGIN: i32 = 14;

const WM_PANEL_TOGGLE: u32 = WM_APP + 10;
const WM_PANEL_SHOW: u32 = WM_APP + 11;
const WM_PANEL_APPEND: u32 = WM_APP + 12;
const WM_PANEL_STATUS: u32 = WM_APP + 13;
const WM_PANEL_QUIT: u32 = WM_APP + 14;
const WM_PANEL_RUN: u32 = WM_APP + 15;

const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const ODS_SELECTED: u32 = 0x0001;

const ID_BTN_SEND: usize = 2001;
const ID_BTN_VOICE: usize = 2002;
const ID_BTN_SEE: usize = 2003;
const ID_BTN_COMMITMENTS: usize = 2004;
const ID_BTN_KEY: usize = 2005;
const ID_BTN_STOP: usize = 2006;
const ID_MODE_AUTO: usize = 2010;
const ID_MODE_GHOST: usize = 2011;
const ID_MODE_TAKEOVER: usize = 2012;
const ID_MODE_POINT: usize = 2013;

const COLOR_BG: COLORREF = COLORREF(0x001C_1512);
const COLOR_SURFACE: COLORREF = COLORREF(0x0029_1F1B);
const COLOR_BTN: COLORREF = COLORREF(0x0038_2B25);
const COLOR_BTN_PRESSED: COLORREF = COLORREF(0x004A_3931);
const COLOR_BTN_BORDER: COLORREF = COLORREF(0x0055_453B);
const COLOR_ACCENT: COLORREF = COLORREF(0x00EB_6325);
const COLOR_ACCENT_PRESSED: COLORREF = COLORREF(0x00C8_4E1D);
const COLOR_TEXT: COLORREF = COLORREF(0x00F9_F5F1);
const COLOR_HEADER: COLORREF = COLORREF(0x00FD_C593);
const COLOR_WINDOW_BORDER: u32 = 0x0052_3D2F;
const DWMSBT_MAINWINDOW: u32 = 2;

#[repr(C)]
struct DrawItemStruct {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    item_action: u32,
    item_state: u32,
    hwnd_item: HWND,
    hdc: HDC,
    rc_item: RECT,
    item_data: usize,
}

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

    fn button_id(self) -> usize {
        match self {
            Self::Auto => ID_MODE_AUTO,
            Self::Ghost => ID_MODE_GHOST,
            Self::Takeover => ID_MODE_TAKEOVER,
            Self::Point => ID_MODE_POINT,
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
    StopRun(usize),
    SetMode(PanelMode),
}

struct PanelState {
    events: Sender<PanelEvent>,
    status_label: HWND,
    transcript: HWND,
    stop: HWND,
    run_id: usize,
    mode: PanelMode,
    mode_buttons: [HWND; 4],
    input: HWND,
    orig_input_proc: WNDPROC,
    brush_bg: HBRUSH,
    brush_surface: HBRUSH,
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
        self.post_string(WM_PANEL_STATUS, format!("Compuse Companion  •  {status}"));
    }

    pub fn set_run(&self, id: Option<usize>) {
        let hwnd = HWND(self.hwnd as *mut c_void);
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_PANEL_RUN, WPARAM(id.unwrap_or(0)), LPARAM(0));
        }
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

fn apply_win11_dark_fluent(hwnd: HWND) {
    let dark: u32 = 1;
    let corners: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let backdrop: u32 = DWMSBT_MAINWINDOW;
    let border: u32 = COLOR_WINDOW_BORDER;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&dark).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corners).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            std::ptr::from_ref(&backdrop).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border).cast(),
            std::mem::size_of::<u32>() as u32,
        );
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

    apply_win11_dark_fluent(hwnd);

    let inner_w = PANEL_WIDTH - 16 - (MARGIN * 2);
    let status_label = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Compuse Companion  •  Ready (Ctrl+Alt+Space)"),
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
                "Welcome to Compuse — Native AI Companion.\r\n\r\nModes (click a pill below):\r\n• Dynamic: adapts as you talk (\"take over\", \"drag\", \"in the background\", \"show me where\")\r\n• Ghost: works in background — never takes your mouse\r\n• Takeover: controls mouse/drag/keyboard (yields if you move mouse)\r\n• Point: highlights UI elements without clicking\r\n\r\nAI Brains (click Setup / AI or type below):\r\n• Paste any API key (Fireworks, OpenAI, Claude, Gemini, Groq...)\r\n• $0 Subscriptions: provider: claude-cli | codex-cli | gemini-cli\r\n• 100% Private Local (<2GB): provider: local-tiny\r\n\r\n"
            ),
            WS_CHILD
                | WS_VISIBLE
                | WS_VSCROLL
                | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY) as u32),
            MARGIN,
            42,
            inner_w,
            344,
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        )
    };
    let stop = create_button(
        hwnd,
        hinstance.into(),
        "[Stop]",
        [MARGIN + inner_w - 78, 392, 78, 28],
        ID_BTN_STOP,
    );

    let mode_y = 428;
    let btn_h = 30;
    let btn_w = (inner_w - 18) / 4;
    let btn_mode_auto = create_button(
        hwnd,
        hinstance.into(),
        "Dynamic",
        [MARGIN, mode_y, btn_w, btn_h],
        ID_MODE_AUTO,
    );
    let btn_mode_ghost = create_button(
        hwnd,
        hinstance.into(),
        "Ghost",
        [MARGIN + btn_w + 6, mode_y, btn_w, btn_h],
        ID_MODE_GHOST,
    );
    let btn_mode_takeover = create_button(
        hwnd,
        hinstance.into(),
        "Takeover",
        [MARGIN + (btn_w + 6) * 2, mode_y, btn_w, btn_h],
        ID_MODE_TAKEOVER,
    );
    let btn_mode_point = create_button(
        hwnd,
        hinstance.into(),
        "Point",
        [MARGIN + (btn_w + 6) * 3, mode_y, btn_w, btn_h],
        ID_MODE_POINT,
    );

    let btn_y = 466;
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
        "Setup / AI",
        [MARGIN + (btn_w + 6) * 3, btn_y, btn_w, btn_h],
        ID_BTN_KEY,
    );

    let input_y = 508;
    let send_w = 78;
    let input = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            MARGIN,
            input_y,
            inner_w - send_w - 8,
            32,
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
        [MARGIN + inner_w - send_w, input_y, send_w, 32],
        ID_BTN_SEND,
    );

    let (
        Ok(status_label),
        Ok(transcript),
        Ok(input),
        Some(stop),
        Some(m_auto),
        Some(m_ghost),
        Some(m_takeover),
        Some(m_point),
    ) = (
        status_label,
        transcript,
        input,
        stop,
        btn_mode_auto,
        btn_mode_ghost,
        btn_mode_takeover,
        btn_mode_point,
    )
    else {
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
    apply_font(stop, font_bold);
    unsafe {
        let _ = ShowWindow(stop, SW_HIDE);
    }
    for ctrl in [
        Some(m_auto),
        Some(m_ghost),
        Some(m_takeover),
        Some(m_point),
        btn_voice,
        btn_see,
        btn_comm,
        btn_key,
        btn_send,
    ]
    .into_iter()
    .flatten()
    {
        apply_font(ctrl, font_bold);
    }

    let brush_bg = unsafe { CreateSolidBrush(COLOR_BG) };
    let brush_surface = unsafe { CreateSolidBrush(COLOR_SURFACE) };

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
        stop,
        run_id: 0,
        mode: PanelMode::Auto,
        mode_buttons: [m_auto, m_ghost, m_takeover, m_point],
        input,
        orig_input_proc,
        brush_bg,
        brush_surface,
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
        let owned = Box::from_raw(state_ptr);
        if !owned.brush_bg.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(owned.brush_bg.0));
        }
        if !owned.brush_surface.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(owned.brush_surface.0));
        }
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
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(BS_OWNERDRAW as u32),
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

fn draw_fluent_button(item: &DrawItemStruct, active_mode: PanelMode) {
    let ctl = item.ctl_id as usize;
    let is_accent = ctl == ID_BTN_SEND || ctl == active_mode.button_id();
    let pressed = (item.item_state & ODS_SELECTED) != 0;
    let fill_color = match (is_accent, pressed) {
        (true, true) => COLOR_ACCENT_PRESSED,
        (true, false) => COLOR_ACCENT,
        (false, true) => COLOR_BTN_PRESSED,
        (false, false) => COLOR_BTN,
    };
    let border_color = if is_accent {
        COLOR_ACCENT
    } else {
        COLOR_BTN_BORDER
    };
    unsafe {
        let bg_brush = CreateSolidBrush(COLOR_BG);
        let _ = FillRect(item.hdc, &item.rc_item, bg_brush);
        let _ = DeleteObject(HGDIOBJ(bg_brush.0));

        let fill_brush = CreateSolidBrush(fill_color);
        let pen = CreatePen(PS_SOLID, 1, border_color);
        let old_brush = SelectObject(item.hdc, HGDIOBJ(fill_brush.0));
        let old_pen = SelectObject(item.hdc, HGDIOBJ(pen.0));
        let _ = RoundRect(
            item.hdc,
            item.rc_item.left,
            item.rc_item.top,
            item.rc_item.right,
            item.rc_item.bottom,
            10,
            10,
        );
        let _ = SelectObject(item.hdc, old_brush);
        let _ = SelectObject(item.hdc, old_pen);
        let _ = DeleteObject(HGDIOBJ(fill_brush.0));
        let _ = DeleteObject(HGDIOBJ(pen.0));

        let _ = SetBkMode(item.hdc, TRANSPARENT);
        let _ = SetTextColor(item.hdc, COLOR_TEXT);
        let label = read_edit_text(item.hwnd_item);
        let mut wide: Vec<u16> = label.encode_utf16().collect();
        let mut rect = item.rc_item;
        let _ = DrawTextW(
            item.hdc,
            &mut wide,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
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
        WM_CTLCOLORSTATIC => {
            if let Some(state) = unsafe { ptr.as_ref() } {
                let hdc = HDC(wparam.0 as *mut c_void);
                let ctrl = HWND(lparam.0 as *mut c_void);
                if ctrl == state.transcript {
                    unsafe {
                        let _ = SetTextColor(hdc, COLOR_TEXT);
                        let _ = SetBkColor(hdc, COLOR_SURFACE);
                    }
                    return LRESULT(state.brush_surface.0 as isize);
                }
                unsafe {
                    let _ = SetTextColor(hdc, COLOR_HEADER);
                    let _ = SetBkColor(hdc, COLOR_BG);
                }
                return LRESULT(state.brush_bg.0 as isize);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CTLCOLOREDIT => {
            if let Some(state) = unsafe { ptr.as_ref() } {
                let hdc = HDC(wparam.0 as *mut c_void);
                unsafe {
                    let _ = SetTextColor(hdc, COLOR_TEXT);
                    let _ = SetBkColor(hdc, COLOR_SURFACE);
                }
                return LRESULT(state.brush_surface.0 as isize);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DRAWITEM => {
            let raw = lparam.0 as *const DrawItemStruct;
            if let Some(item) = unsafe { raw.as_ref() } {
                let active_mode = unsafe { ptr.as_ref() }.map_or(PanelMode::Auto, |s| s.mode);
                draw_fluent_button(item, active_mode);
                return LRESULT(1);
            }
            LRESULT(0)
        }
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
        WM_PANEL_RUN => {
            if let Some(state) = unsafe { ptr.as_mut() } {
                state.run_id = wparam.0;
                let stop = state.stop;
                unsafe {
                    let _ = ShowWindow(stop, if wparam.0 == 0 { SW_HIDE } else { SW_SHOW });
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xffff;
            if let Some(state) = unsafe { ptr.as_mut() } {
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
                    ID_BTN_STOP if state.run_id != 0 => {
                        let _ = state.events.send(PanelEvent::StopRun(state.run_id));
                    }
                    ID_MODE_AUTO | ID_MODE_GHOST | ID_MODE_TAKEOVER | ID_MODE_POINT => {
                        let next = match cmd {
                            ID_MODE_GHOST => PanelMode::Ghost,
                            ID_MODE_TAKEOVER => PanelMode::Takeover,
                            ID_MODE_POINT => PanelMode::Point,
                            _ => PanelMode::Auto,
                        };
                        state.mode = next;
                        for btn in state.mode_buttons {
                            unsafe {
                                let _ = InvalidateRect(Some(btn), None, false);
                            }
                        }
                        let _ = state.events.send(PanelEvent::SetMode(next));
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
