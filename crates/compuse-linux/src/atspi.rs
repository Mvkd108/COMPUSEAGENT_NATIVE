use std::process::{Command, Stdio};

use compuse_agent::{Bounds, ElementStates, RawElement};

use crate::mapping::{HandlePayload, capabilities, encode_handle, is_password, role_for};

const MAX_NODES: usize = 256;
const MAX_DEPTH: u16 = 10;

pub fn atspi_bus_address() -> Option<String> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.a11y.Bus",
            "--object-path",
            "/org/a11y/bus",
            "--method",
            "org.a11y.Bus.GetAddress",
        ])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_single_quoted(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_single_quoted(text: &str) -> Option<String> {
    let single = text.find('\'');
    let double = text.find('"');
    let (start, quote) = match (single, double) {
        (Some(s), Some(d)) if s < d => (s, '\''),
        (Some(_), Some(d)) => (d, '"'),
        (Some(s), None) => (s, '\''),
        (None, Some(d)) => (d, '"'),
        (None, None) => return None,
    };
    let rest = &text[start + 1..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                match escaped {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '\\' => out.push('\\'),
                    '\'' => out.push('\''),
                    '"' => out.push('"'),
                    other => out.push(other),
                }
            }
        } else if ch == quote {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

pub fn parse_child_refs(text: &str) -> Vec<(String, String)> {
    let mut refs = Vec::new();
    let mut rest = text;
    while let Some(first_start) = rest.find('\'') {
        let after_first = &rest[first_start + 1..];
        let Some(first_end) = after_first.find('\'') else {
            break;
        };
        let bus = &after_first[..first_end];
        let after_bus = &after_first[first_end + 1..];
        let Some(second_start) = after_bus.find('\'') else {
            break;
        };
        let after_second = &after_bus[second_start + 1..];
        let Some(second_end) = after_second.find('\'') else {
            break;
        };
        let path = &after_second[..second_end];
        if path.starts_with('/') {
            refs.push((bus.to_owned(), path.to_owned()));
        }
        rest = &after_second[second_end + 1..];
    }
    refs
}

pub fn parse_extents(text: &str) -> Option<Bounds> {
    let numbers: Vec<i32> = text
        .split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter(|part| !part.is_empty() && *part != "-")
        .filter_map(|part| part.parse::<i32>().ok())
        .collect();
    if numbers.len() < 4 {
        return None;
    }
    Some(Bounds {
        x: numbers[0],
        y: numbers[1],
        width: numbers[2].max(0),
        height: numbers[3].max(0),
    })
}

fn call_atspi(
    address: &str,
    dest: &str,
    path: &str,
    method: &str,
    args: &[&str],
) -> Option<String> {
    let mut cmd = Command::new("gdbus");
    cmd.args([
        "call",
        "--address",
        address,
        "--dest",
        dest,
        "--object-path",
        path,
        "--method",
        method,
    ]);
    cmd.args(args);
    let output = cmd.stdin(Stdio::null()).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn get_property(address: &str, dest: &str, path: &str, iface: &str, prop: &str) -> Option<String> {
    call_atspi(
        address,
        dest,
        path,
        "org.freedesktop.DBus.Properties.Get",
        &[iface, prop],
    )
    .and_then(|reply| parse_single_quoted(&reply))
}

fn get_role_name(address: &str, dest: &str, path: &str) -> String {
    call_atspi(
        address,
        dest,
        path,
        "org.a11y.atspi.Accessible.GetRoleName",
        &[],
    )
    .and_then(|reply| parse_single_quoted(&reply))
    .unwrap_or_else(|| "unknown".to_owned())
}

fn get_extents(address: &str, dest: &str, path: &str) -> Bounds {
    call_atspi(
        address,
        dest,
        path,
        "org.a11y.atspi.Component.GetExtents",
        &["0"],
    )
    .and_then(|reply| parse_extents(&reply))
    .unwrap_or_default()
}

fn get_children(address: &str, dest: &str, path: &str) -> Vec<(String, String)> {
    call_atspi(
        address,
        dest,
        path,
        "org.a11y.atspi.Accessible.GetChildren",
        &[],
    )
    .map(|reply| parse_child_refs(&reply))
    .unwrap_or_default()
}

fn get_text_value(address: &str, dest: &str, path: &str) -> Option<String> {
    call_atspi(
        address,
        dest,
        path,
        "org.a11y.atspi.Text.GetText",
        &["0", "256"],
    )
    .and_then(|reply| parse_single_quoted(&reply))
    .filter(|value| !value.is_empty())
}

pub fn parse_state_bitset(text: &str) -> ElementStates {
    let words: Vec<u32> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|part| part.parse::<u32>().ok())
        .collect();
    let low = words.first().copied().unwrap_or(0);
    let bit = |n: u32| (low & (1u32 << n)) != 0;
    ElementStates {
        enabled: bit(7),
        focused: bit(11),
        checked: if bit(4) { Some(true) } else { None },
        expanded: if bit(8) {
            Some(true)
        } else if bit(9) {
            Some(false)
        } else {
            None
        },
        selected: if bit(24) { Some(true) } else { None },
    }
}

fn get_states(address: &str, bus: &str, path: &str) -> ElementStates {
    call_atspi(
        address,
        bus,
        path,
        "org.a11y.atspi.Accessible.GetState",
        &[],
    )
    .map(|reply| parse_state_bitset(&reply))
    .unwrap_or_default()
}

pub fn walk_application(app_name: &str, window_title: Option<&str>) -> Vec<RawElement> {
    let Some(address) = atspi_bus_address() else {
        return Vec::new();
    };
    let root_children = get_children(
        &address,
        "org.a11y.atspi.Registry",
        "/org/a11y/atspi/accessible/root",
    );
    let needle = app_name.trim().to_ascii_lowercase();
    let target_app = root_children.into_iter().find(|(bus, path)| {
        let name = get_property(&address, bus, path, "org.a11y.atspi.Accessible", "Name")
            .unwrap_or_default()
            .to_ascii_lowercase();
        !needle.is_empty() && (name == needle || name.contains(&needle) || needle.contains(&name))
    });
    let Some((app_bus, app_path)) = target_app else {
        return Vec::new();
    };
    let mut elements = Vec::new();
    if let Some(title) = window_title.map(str::trim).filter(|t| !t.is_empty()) {
        let title_lower = title.to_ascii_lowercase();
        let frames: Vec<(String, String, String)> = get_children(&address, &app_bus, &app_path)
            .into_iter()
            .map(|(bus, path)| {
                let name = get_property(&address, &bus, &path, "org.a11y.atspi.Accessible", "Name")
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase();
                (bus, path, name)
            })
            .collect();
        let matched = frames
            .iter()
            .find(|(_, _, name)| !name.is_empty() && *name == title_lower)
            .or_else(|| {
                frames.iter().find(|(_, _, name)| {
                    !name.is_empty()
                        && (title_lower.contains(name.as_str()) || name.contains(&title_lower))
                })
            });
        if let Some((frame_bus, frame_path, _)) = matched {
            walk_node(&address, frame_bus, frame_path, 0, &mut elements);
        }
        return elements;
    }
    walk_node(&address, &app_bus, &app_path, 0, &mut elements);
    elements
}

fn walk_node(address: &str, bus: &str, path: &str, depth: u16, out: &mut Vec<RawElement>) {
    if out.len() >= MAX_NODES || depth > MAX_DEPTH {
        return;
    }
    let role_name = get_role_name(address, bus, path);
    let password = is_password(&role_name);
    let name = if password {
        String::new()
    } else {
        get_property(address, bus, path, "org.a11y.atspi.Accessible", "Name").unwrap_or_default()
    };
    let bounds = get_extents(address, bus, path);
    let value = if password {
        None
    } else if matches!(
        role_name
            .to_ascii_lowercase()
            .replace(['_', ' '], "-")
            .as_str(),
        "text" | "entry" | "combo-box" | "spin-button"
    ) {
        get_text_value(address, bus, path)
    } else {
        None
    };
    let states = get_states(address, bus, path);
    let center_x = bounds.x + bounds.width / 2;
    let center_y = bounds.y + bounds.height / 2;
    let handle = encode_handle(&HandlePayload {
        bus_name: bus.to_owned(),
        object_path: path.to_owned(),
        center_x,
        center_y,
        is_password: password,
    });
    let caps = capabilities(&role_name, password, &[], &[]);
    out.push(RawElement {
        handle,
        depth,
        role: role_for(&role_name),
        name,
        value,
        is_password: password,
        states,
        capabilities: caps,
        bounds,
        automation_id: None,
    });
    if depth < MAX_DEPTH && out.len() < MAX_NODES {
        for (child_bus, child_path) in get_children(address, bus, path) {
            if out.len() >= MAX_NODES {
                break;
            }
            walk_node(address, &child_bus, &child_path, depth + 1, out);
        }
    }
}

pub fn grab_focus(bus_name: &str, object_path: &str) -> bool {
    if bus_name.is_empty() || object_path.is_empty() {
        return false;
    }
    let Some(address) = atspi_bus_address() else {
        return false;
    };
    call_atspi(
        &address,
        bus_name,
        object_path,
        "org.a11y.atspi.Component.GrabFocus",
        &[],
    )
    .is_some_and(|reply| reply.contains("true"))
}

pub fn do_action(bus_name: &str, object_path: &str, action_index: i32) -> bool {
    if bus_name.is_empty() || object_path.is_empty() {
        return false;
    }
    let Some(address) = atspi_bus_address() else {
        return false;
    };
    let idx = action_index.to_string();
    call_atspi(
        &address,
        bus_name,
        object_path,
        "org.a11y.atspi.Action.DoAction",
        &[&idx],
    )
    .is_some_and(|reply| reply.contains("true"))
}

pub fn set_text_contents(bus_name: &str, object_path: &str, text: &str) -> bool {
    if bus_name.is_empty() || object_path.is_empty() {
        return false;
    }
    let Some(address) = atspi_bus_address() else {
        return false;
    };
    call_atspi(
        &address,
        bus_name,
        object_path,
        "org.a11y.atspi.EditableText.SetTextContents",
        &[text],
    )
    .is_some_and(|reply| reply.contains("true"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gdbus_strings_children_and_extents() {
        assert_eq!(
            parse_single_quoted("('unix:path=/run/user/1000/at-spi/bus_0',)"),
            Some("unix:path=/run/user/1000/at-spi/bus_0".to_owned())
        );
        let children = parse_child_refs(
            "([(':1.14', objectpath '/org/a11y/atspi/accessible/1'), (':1.14', '/org/a11y/atspi/accessible/2')],)",
        );
        assert_eq!(
            children,
            vec![
                (
                    ":1.14".to_owned(),
                    "/org/a11y/atspi/accessible/1".to_owned()
                ),
                (
                    ":1.14".to_owned(),
                    "/org/a11y/atspi/accessible/2".to_owned()
                ),
            ]
        );
        assert_eq!(
            parse_extents("((12, 34, 800, 600),)"),
            Some(Bounds {
                x: 12,
                y: 34,
                width: 800,
                height: 600,
            })
        );
    }
}
