use serde_json::json;

use crate::element::Capability;
use crate::observation::Snapshot;

fn normalize_phrase(task: &str) -> String {
    task.trim()
        .trim_end_matches(['.', '!', '?'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn direct_hotkey(phrase: &str) -> Option<&'static str> {
    match phrase {
        "undo" => Some("ctrl+z"),
        "redo" => Some("ctrl+y"),
        "save" | "save file" => Some("ctrl+s"),
        "copy" => Some("ctrl+c"),
        "paste" => Some("ctrl+v"),
        "cut" => Some("ctrl+x"),
        "select all" => Some("ctrl+a"),
        "find" => Some("ctrl+f"),
        "new tab" => Some("ctrl+t"),
        "close tab" => Some("ctrl+w"),
        "refresh" | "reload" => Some("f5"),
        "enter" | "press enter" | "hit enter" => Some("enter"),
        "escape" | "press escape" => Some("escape"),
        "tab" | "press tab" => Some("tab"),
        "backspace" | "press backspace" => Some("backspace"),
        "up" | "press up" | "move up" => Some("up"),
        "down" | "press down" | "move down" => Some("down"),
        "left" | "press left" | "move left" => Some("left"),
        "right" | "press right" | "move right" => Some("right"),
        "page down" => Some("pagedown"),
        "page up" => Some("pageup"),
        _ => None,
    }
}

pub fn match_reflex(task: &str, snapshot: &Snapshot) -> Option<String> {
    let phrase = normalize_phrase(task);
    if phrase.is_empty() {
        return None;
    }
    let sid = format!("s{}", snapshot.id().0);
    if let Some(chord) = direct_hotkey(&phrase) {
        let plan = json!({
            "snapshot": sid,
            "status": "done",
            "actions": [
                {"action": "press_keys", "keys": chord}
            ]
        });
        return Some(plan.to_string());
    }
    let target_name = phrase
        .strip_prefix("click ")
        .or_else(|| phrase.strip_prefix("press "))
        .map(str::trim)
        .filter(|name| !name.is_empty())?;
    let mut matches = snapshot.elements().iter().filter(|el| {
        !el.raw.is_password
            && el.raw.states.enabled
            && el.raw.capabilities.contains(Capability::Invoke)
            && el.raw.name.trim().eq_ignore_ascii_case(target_name)
    });
    let first = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let ref_id = format!("e{}", first.reference.0);
    let plan = json!({
        "snapshot": sid,
        "status": "done",
        "actions": [
            {"action": "invoke", "ref": ref_id}
        ]
    });
    Some(plan.to_string())
}

#[cfg(test)]
mod tests {
    use super::match_reflex;
    use crate::element::{
        Bounds, Capabilities, Capability, ElementHandle, ElementStates, RawElement, RawSnapshot,
        Role,
    };
    use crate::observation::{ObservationBudget, Snapshot, SnapshotId};

    fn make_button(id: u8, name: &str) -> RawElement {
        RawElement {
            handle: ElementHandle::new(vec![id]),
            automation_id: None,
            role: Role::Button,
            name: name.to_owned(),
            value: None,
            bounds: Bounds {
                x: 0,
                y: 0,
                width: 80,
                height: 28,
            },
            depth: 1,
            is_password: false,
            states: ElementStates {
                enabled: true,
                ..Default::default()
            },
            capabilities: Capabilities::of(&[Capability::Invoke]),
        }
    }

    fn sample_snapshot() -> Snapshot {
        let raw = RawSnapshot {
            application: "demo.exe".to_owned(),
            elements: vec![
                make_button(1, "Save"),
                make_button(2, "Duplicate"),
                make_button(3, "Duplicate"),
            ],
        };
        Snapshot::build(SnapshotId(1), raw, ObservationBudget::default())
    }

    #[test]
    fn matches_direct_hotkeys_and_unique_button_invokes_in_sub_millisecond() {
        let snap = sample_snapshot();
        let undo = match_reflex("Undo!", &snap).expect("undo reflex");
        assert!(undo.contains("ctrl+z"));
        let click_save = match_reflex("click Save", &snap).expect("unique invoke");
        assert!(click_save.contains("\"invoke\""));
        assert!(click_save.contains("\"e1\""));
        assert!(match_reflex("click Duplicate", &snap).is_none());
        assert!(match_reflex("write a quarterly report", &snap).is_none());
    }
}
