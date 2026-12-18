use std::fmt;
use std::process::{Command as ProcessCommand, Stdio};

use compuse_agent::{
    Backend, BackendError, Bounds, Capabilities, Capability, Command, Direction, ElementHandle,
    ElementStates, KeyChord, RawElement, RawSnapshot, Role,
};

use crate::atspi;
use crate::capture;
use crate::desktop::{self, LinuxWindowInfo};
use crate::mapping::{
    DisplayServer, HandlePayload, decode_handle, encode_handle, xdotool_chord, ydotool_key_args,
};

const VISION_CAPTURE_WIDTH: u32 = 768;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttachError {
    NoDisplay,
    WindowNotFound(String),
    NoActiveWindow,
}

impl fmt::Display for AttachError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDisplay => formatter.write_str("no X11 DISPLAY or WAYLAND_DISPLAY is active"),
            Self::WindowNotFound(query) => {
                write!(formatter, "could not find a Linux window matching {query}")
            }
            Self::NoActiveWindow => formatter.write_str("could not find an active Linux window"),
        }
    }
}

impl std::error::Error for AttachError {}

#[derive(Clone, Debug)]
pub struct LinuxWindowTarget {
    info: LinuxWindowInfo,
}

impl LinuxWindowTarget {
    pub fn foreground() -> Result<Self, AttachError> {
        if DisplayServer::detect() == DisplayServer::Unknown {
            return Err(AttachError::NoDisplay);
        }
        let info = desktop::active_window().ok_or(AttachError::NoActiveWindow)?;
        Ok(Self { info })
    }

    pub fn from_query(query: &str) -> Result<Self, AttachError> {
        if DisplayServer::detect() == DisplayServer::Unknown {
            return Err(AttachError::NoDisplay);
        }
        let info = desktop::find_window(query)
            .ok_or_else(|| AttachError::WindowNotFound(query.to_owned()))?;
        Ok(Self { info })
    }

    pub fn window_id(&self) -> &str {
        &self.info.window_id
    }

    pub fn image_name(&self) -> &str {
        &self.info.image_name
    }

    pub fn process_id(&self) -> u32 {
        self.info.pid
    }

    pub fn title(&self) -> &str {
        &self.info.title
    }
}

pub struct LinuxBackend {
    target: LinuxWindowTarget,
    display: DisplayServer,
}

impl LinuxBackend {
    pub fn attach(target: LinuxWindowTarget) -> Result<Self, AttachError> {
        let display = DisplayServer::detect();
        if display == DisplayServer::Unknown {
            return Err(AttachError::NoDisplay);
        }
        Ok(Self { target, display })
    }

    pub fn attach_foreground() -> Result<Self, AttachError> {
        Self::attach(LinuxWindowTarget::foreground()?)
    }

    pub fn target(&self) -> &LinuxWindowTarget {
        &self.target
    }

    fn bounds(&self) -> Bounds {
        if let Some((x, y, width, height)) = desktop::window_geometry(self.target.window_id()) {
            Bounds {
                x,
                y,
                width: width.max(1),
                height: height.max(1),
            }
        } else {
            Bounds {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }
        }
    }

    fn click_coords(&self, x: i32, y: i32) -> Result<(), BackendError> {
        let _ = desktop::activate_window(self.target.window_id());
        match self.display {
            DisplayServer::Wayland => {
                if run_tool(
                    "ydotool",
                    &[
                        "mousemove",
                        "--absolute",
                        "-x",
                        &x.to_string(),
                        "-y",
                        &y.to_string(),
                    ],
                ) && run_tool("ydotool", &["click", "0xC0"])
                {
                    return Ok(());
                }
                if run_tool(
                    "xdotool",
                    &[
                        "mousemove",
                        "--sync",
                        &x.to_string(),
                        &y.to_string(),
                        "click",
                        "1",
                    ],
                ) {
                    return Ok(());
                }
                Err(BackendError::Unavailable)
            }
            DisplayServer::X11 => {
                if run_tool(
                    "xdotool",
                    &[
                        "mousemove",
                        "--sync",
                        &x.to_string(),
                        &y.to_string(),
                        "click",
                        "1",
                    ],
                ) {
                    Ok(())
                } else {
                    Err(BackendError::Unavailable)
                }
            }
            DisplayServer::Unknown => Err(BackendError::Unavailable),
        }
    }

    fn drag_coords(&self, x1: i32, y1: i32, x2: i32, y2: i32) -> Result<(), BackendError> {
        let _ = desktop::activate_window(self.target.window_id());
        if run_tool(
            "xdotool",
            &[
                "mousemove",
                "--sync",
                &x1.to_string(),
                &y1.to_string(),
                "mousedown",
                "1",
                "mousemove",
                "--sync",
                &x2.to_string(),
                &y2.to_string(),
                "mouseup",
                "1",
            ],
        ) {
            return Ok(());
        }
        Err(BackendError::Unavailable)
    }

    fn ensure_target_active(&self) -> Result<(), BackendError> {
        desktop::activate_window(self.target.window_id()).map_err(|_| BackendError::Unavailable)
    }

    fn move_pointer(&self, x: i32, y: i32) -> Result<(), BackendError> {
        self.ensure_target_active()?;
        let xs = x.to_string();
        let ys = y.to_string();
        if run_tool("xdotool", &["mousemove", "--sync", &xs, &ys]) {
            Ok(())
        } else {
            Err(BackendError::Unavailable)
        }
    }

    fn type_text(&self, text: &str) -> Result<(), BackendError> {
        self.ensure_target_active()?;
        match self.display {
            DisplayServer::Wayland => {
                if run_tool_stdin("ydotool", &["type", "--file", "-"], text)
                    || run_tool_stdin(
                        "xdotool",
                        &["type", "--clearmodifiers", "--file", "-"],
                        text,
                    )
                {
                    Ok(())
                } else {
                    Err(BackendError::Unavailable)
                }
            }
            DisplayServer::X11 => {
                if run_tool_stdin(
                    "xdotool",
                    &["type", "--clearmodifiers", "--file", "-"],
                    text,
                ) {
                    Ok(())
                } else {
                    Err(BackendError::Unavailable)
                }
            }
            DisplayServer::Unknown => Err(BackendError::Unavailable),
        }
    }

    fn send_key(&self, chord: KeyChord) -> Result<(), BackendError> {
        self.ensure_target_active()?;
        match self.display {
            DisplayServer::Wayland => {
                if let Some(args) = ydotool_key_args(chord) {
                    let mut full = Vec::with_capacity(args.len() + 1);
                    full.push("key".to_owned());
                    full.extend(args);
                    let refs: Vec<&str> = full.iter().map(String::as_str).collect();
                    if run_tool("ydotool", &refs) {
                        return Ok(());
                    }
                }
                let x_chord = xdotool_chord(chord);
                if run_tool("xdotool", &["key", "--clearmodifiers", &x_chord]) {
                    Ok(())
                } else {
                    Err(BackendError::Unavailable)
                }
            }
            DisplayServer::X11 => {
                let x_chord = xdotool_chord(chord);
                if run_tool("xdotool", &["key", "--clearmodifiers", &x_chord]) {
                    Ok(())
                } else {
                    Err(BackendError::Unavailable)
                }
            }
            DisplayServer::Unknown => Err(BackendError::Unavailable),
        }
    }

    fn scroll_direction(&self, direction: Direction) -> Result<(), BackendError> {
        self.ensure_target_active()?;
        let button = match direction {
            Direction::Up => "4",
            Direction::Down => "5",
            Direction::Left => "6",
            Direction::Right => "7",
        };
        if run_tool("xdotool", &["click", "--repeat", "3", button]) {
            Ok(())
        } else {
            Err(BackendError::Unavailable)
        }
    }
}

fn run_tool(program: &str, args: &[&str]) -> bool {
    ProcessCommand::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn run_tool_stdin(program: &str, args: &[&str], input: &str) -> bool {
    use std::io::Write;
    let Ok(mut child) = ProcessCommand::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(input.as_bytes()).is_err()
    {
        return false;
    }
    child.wait().is_ok_and(|status| status.success())
}

fn norm_to_pixel(norm: u16, origin: i32, span: i32) -> i32 {
    let clamped = i64::from(norm.min(1000));
    let offset = (clamped * i64::from(span.max(1))) / 1000;
    origin.saturating_add(i32::try_from(offset).unwrap_or(0))
}

impl Backend for LinuxBackend {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        let live_title = desktop::window_title(self.target.window_id())
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| self.target.title().to_owned());
        let mut elements = atspi::walk_application(self.target.image_name(), Some(&live_title));
        if elements.is_empty() {
            let bounds = self.bounds();
            let handle = encode_handle(&HandlePayload {
                bus_name: String::new(),
                object_path: String::new(),
                center_x: bounds.x + bounds.width / 2,
                center_y: bounds.y + bounds.height / 2,
                is_password: false,
            });
            elements.push(RawElement {
                handle,
                depth: 0,
                role: Role::Window,
                name: self.target.title().to_owned(),
                value: None,
                is_password: false,
                states: ElementStates {
                    enabled: true,
                    focused: true,
                    ..ElementStates::default()
                },
                capabilities: Capabilities::of(&[Capability::Focus, Capability::Scroll]),
                bounds,
                automation_id: None,
            });
        }
        Ok(RawSnapshot {
            application: self.target.image_name().to_owned(),
            elements,
        })
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        let payload = target.and_then(decode_handle);
        match command {
            Command::Invoke
            | Command::Toggle
            | Command::Expand
            | Command::Collapse
            | Command::Select => {
                let p = payload.ok_or(BackendError::StaleElement)?;
                if atspi::do_action(&p.bus_name, &p.object_path, 0) {
                    return Ok(());
                }
                self.click_coords(p.center_x, p.center_y)
            }
            Command::Focus | Command::ScrollIntoView => {
                let p = payload.ok_or(BackendError::StaleElement)?;
                if atspi::grab_focus(&p.bus_name, &p.object_path) {
                    Ok(())
                } else {
                    self.ensure_target_active()
                }
            }
            Command::SetValue(text) => {
                let p = payload.ok_or(BackendError::StaleElement)?;
                if p.is_password {
                    return Err(BackendError::Unsupported);
                }
                if !atspi::grab_focus(&p.bus_name, &p.object_path) {
                    self.click_coords(p.center_x, p.center_y)?;
                }
                self.ensure_target_active()?;
                let _ = run_tool(
                    "xdotool",
                    &["key", "--clearmodifiers", "ctrl+a", "BackSpace"],
                );
                self.type_text(text)
            }
            Command::Scroll(direction) => {
                if let Some(p) = payload {
                    let _ = self.move_pointer(p.center_x, p.center_y);
                }
                self.scroll_direction(*direction)
            }
            Command::Key(chord) => self.send_key(*chord),
            Command::TypeText(text) => self.type_text(text),
            Command::ClickPoint { x, y } => {
                let b = self.bounds();
                let px = norm_to_pixel(*x, b.x, b.width);
                let py = norm_to_pixel(*y, b.y, b.height);
                self.click_coords(px, py)
            }
            Command::Drag {
                from_x,
                from_y,
                to_x,
                to_y,
            } => {
                let b = self.bounds();
                let x1 = norm_to_pixel(*from_x, b.x, b.width);
                let y1 = norm_to_pixel(*from_y, b.y, b.height);
                let x2 = norm_to_pixel(*to_x, b.x, b.width);
                let y2 = norm_to_pixel(*to_y, b.y, b.height);
                self.drag_coords(x1, y1, x2, y2)
            }
            Command::SwitchApp(app) => {
                let next = LinuxWindowTarget::from_query(app).map_err(|_| BackendError::Failed)?;
                desktop::activate_window(next.window_id()).map_err(|_| BackendError::Failed)?;
                self.target = next;
                Ok(())
            }
            Command::Navigate(_) | Command::Tool { .. } => Err(BackendError::Unsupported),
        }
    }

    fn capture_png_data_url(&mut self) -> Option<String> {
        capture::capture_window_in_memory(Some(self.target.window_id()), VISION_CAPTURE_WIDTH)
            .ok()
            .map(|frame| frame.to_data_url())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_normalized_coordinates_to_window_pixels() {
        assert_eq!(norm_to_pixel(0, 100, 1000), 100);
        assert_eq!(norm_to_pixel(500, 100, 1000), 600);
        assert_eq!(norm_to_pixel(1000, 100, 1000), 1100);
        assert_eq!(norm_to_pixel(1500, 100, 1000), 1100);
    }
}
