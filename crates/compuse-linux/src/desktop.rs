use std::io;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinuxWindowInfo {
    pub window_id: String,
    pub pid: u32,
    pub image_name: String,
    pub title: String,
    pub is_foreground: bool,
}

pub fn process_name_for_pid(pid: u32) -> String {
    if pid == 0 {
        return "unknown".to_owned();
    }
    let path = format!("/proc/{pid}/comm");
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("pid-{pid}"))
}

pub fn normalize_window_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        if let Ok(value) = u64::from_str_radix(hex, 16) {
            return format!("0x{value:x}");
        }
    } else if let Ok(value) = trimmed.parse::<u64>() {
        return format!("0x{value:x}");
    }
    trimmed.to_ascii_lowercase()
}

pub fn parse_active_window_id(output: &str) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(last) = trimmed.split_whitespace().last() {
        let normalized = normalize_window_id(last);
        if normalized != "0x0" && normalized != "0" {
            return Some(normalized);
        }
    }
    None
}

pub fn active_window_id() -> Option<String> {
    if let Ok(output) = Command::new("xdotool")
        .arg("getactivewindow")
        .stdin(Stdio::null())
        .output()
        && output.status.success()
        && let Some(id) = parse_active_window_id(&String::from_utf8_lossy(&output.stdout))
    {
        return Some(id);
    }
    if let Ok(output) = Command::new("xprop")
        .args(["-root", "_NET_ACTIVE_WINDOW"])
        .stdin(Stdio::null())
        .output()
        && output.status.success()
    {
        return parse_active_window_id(&String::from_utf8_lossy(&output.stdout));
    }
    None
}

pub fn parse_wmctrl_line(line: &str, active_id: Option<&str>) -> Option<LinuxWindowInfo> {
    let mut parts = line.split_whitespace();
    let raw_id = parts.next()?;
    let _desktop = parts.next()?;
    let pid = parts.next()?.parse::<u32>().unwrap_or(0);
    let _host = parts.next()?;
    let title = parts.collect::<Vec<_>>().join(" ");
    let window_id = normalize_window_id(raw_id);
    let image_name = process_name_for_pid(pid);
    let is_foreground = active_id.is_some_and(|active| active == window_id);
    Some(LinuxWindowInfo {
        window_id,
        pid,
        image_name,
        title,
        is_foreground,
    })
}

pub fn list_windows() -> Vec<LinuxWindowInfo> {
    let active = active_window_id();
    if let Ok(output) = Command::new("wmctrl")
        .arg("-lp")
        .stdin(Stdio::null())
        .output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let windows: Vec<LinuxWindowInfo> = text
            .lines()
            .filter_map(|line| parse_wmctrl_line(line, active.as_deref()))
            .collect();
        if !windows.is_empty() {
            return windows;
        }
    }
    if let Some(id) = active {
        let title = window_title(&id).unwrap_or_default();
        let pid = window_pid(&id).unwrap_or(0);
        return vec![LinuxWindowInfo {
            window_id: id,
            pid,
            image_name: process_name_for_pid(pid),
            title,
            is_foreground: true,
        }];
    }
    Vec::new()
}

pub fn window_title(window_id: &str) -> Option<String> {
    let output = Command::new("xdotool")
        .args(["getwindowname", window_id])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn window_pid(window_id: &str) -> Option<u32> {
    let output = Command::new("xdotool")
        .args(["getwindowpid", window_id])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u32>()
        .ok()
}

pub fn window_geometry(window_id: &str) -> Option<(i32, i32, i32, i32)> {
    let output = Command::new("xdotool")
        .args(["getwindowgeometry", "--shell", window_id])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_xdotool_geometry(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_xdotool_geometry(text: &str) -> Option<(i32, i32, i32, i32)> {
    let mut x = None;
    let mut y = None;
    let mut width = None;
    let mut height = None;
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let parsed = value.trim().parse::<i32>().ok();
            match key.trim() {
                "X" => x = parsed,
                "Y" => y = parsed,
                "WIDTH" => width = parsed,
                "HEIGHT" => height = parsed,
                _ => {}
            }
        }
    }
    Some((x?, y?, width?, height?))
}

pub fn active_window() -> Option<LinuxWindowInfo> {
    let windows = list_windows();
    windows
        .iter()
        .find(|win| win.is_foreground)
        .cloned()
        .or_else(|| windows.into_iter().next())
}

pub fn find_window(query: &str) -> Option<LinuxWindowInfo> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return active_window();
    }
    let windows = list_windows();
    windows
        .iter()
        .find(|win| win.image_name.to_ascii_lowercase() == needle)
        .or_else(|| {
            windows.iter().find(|win| {
                win.image_name.to_ascii_lowercase().contains(&needle)
                    || win.title.to_ascii_lowercase().contains(&needle)
            })
        })
        .cloned()
}

pub fn activate_window(window_id: &str) -> io::Result<()> {
    let status = Command::new("xdotool")
        .args(["windowactivate", "--sync", window_id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if status.is_ok_and(|s| s.success()) {
        return Ok(());
    }
    let fallback = Command::new("wmctrl")
        .args(["-ia", window_id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if fallback.success() {
        Ok(())
    } else {
        Err(io::Error::other("could not activate target window"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wmctrl_and_active_window_ids() {
        assert_eq!(
            parse_active_window_id("_NET_ACTIVE_WINDOW(WINDOW): window id # 0x02a00007"),
            Some("0x2a00007".to_owned())
        );
        assert_eq!(
            parse_active_window_id("44040199"),
            Some("0x2a00007".to_owned())
        );
        let parsed = parse_wmctrl_line(
            "0x02a00007  0 12345 host Mozilla Firefox",
            Some("0x2a00007"),
        )
        .expect("parsed");
        assert_eq!(parsed.window_id, "0x2a00007");
        assert_eq!(parsed.pid, 12345);
        assert_eq!(parsed.title, "Mozilla Firefox");
        assert!(parsed.is_foreground);
    }

    #[test]
    fn parses_xdotool_shell_geometry() {
        let sample = "WINDOW=44040199\nX=10\nY=20\nWIDTH=1280\nHEIGHT=720\nSCREEN=0\n";
        assert_eq!(parse_xdotool_geometry(sample), Some((10, 20, 1280, 720)));
    }
}
