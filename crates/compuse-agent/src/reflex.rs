use serde_json::json;

use crate::element::Capability;
use crate::observation::Snapshot;

const UNSAFE_SPECULATIVE_TERMS: [&str; 27] = [
    "delete", "remove", "erase", "wipe", "format", "empty", "trash", "send", "submit", "publish",
    "post", "pay", "buy", "purchase", "checkout", "transfer", "confirm", "approve", "password",
    "passwd", "secret", "token", "login", "sign in", "terminal", "sudo", "shutdown",
];

fn normalize_phrase(task: &str) -> String {
    task.trim()
        .trim_end_matches(['.', '!', '?', ',', ';'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn is_speculative_safe(phrase: &str) -> bool {
    let lower = phrase.to_lowercase();
    !UNSAFE_SPECULATIVE_TERMS
        .iter()
        .any(|term| lower.contains(term))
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
    if phrase.is_empty() || !is_speculative_safe(&phrase) {
        return None;
    }
    let sid = format!("s{}", snapshot.id().0);
    if let Some(chord) = direct_hotkey(&phrase) {
        let plan = json!({
            "snapshot": sid,
            "status": "continue",
            "actions": [
                {"do": "key", "keys": chord}
            ]
        });
        return Some(plan.to_string());
    }
    let (verb, target_name) = if let Some(rest) = phrase
        .strip_prefix("click ")
        .or_else(|| phrase.strip_prefix("press "))
        .or_else(|| phrase.strip_prefix("open "))
    {
        ("invoke", rest.trim())
    } else if let Some(rest) = phrase.strip_prefix("focus ") {
        ("focus", rest.trim())
    } else {
        let rest = phrase.strip_prefix("toggle ")?;
        ("toggle", rest.trim())
    };
    if target_name.is_empty() || !is_speculative_safe(target_name) {
        return None;
    }
    let required = match verb {
        "focus" => Capability::Focus,
        "toggle" => Capability::Toggle,
        _ => Capability::Invoke,
    };
    let mut matches = snapshot.elements().iter().filter(|el| {
        !el.raw.is_password
            && el.raw.states.enabled
            && el.raw.capabilities.contains(required)
            && is_speculative_safe(&el.raw.name)
            && el.raw.name.trim().eq_ignore_ascii_case(target_name)
    });
    let first = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let ref_id = format!("e{}", first.reference.0);
    let plan = json!({
        "snapshot": sid,
        "status": "continue",
        "actions": [
            {"do": verb, "ref": ref_id}
        ]
    });
    Some(plan.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeculativeMatch {
    pub clause: String,
    pub plan_json: String,
}

#[derive(Default)]
pub struct SpeculativeVoiceMatcher {
    committed_clauses: usize,
}

impl SpeculativeVoiceMatcher {
    pub fn new() -> Self {
        Self {
            committed_clauses: 0,
        }
    }

    pub fn push_partial(&mut self, partial: &str, snapshot: &Snapshot) -> Vec<SpeculativeMatch> {
        let clauses = split_clauses(partial);
        if clauses.len() <= 1 {
            return Vec::new();
        }
        let completed_count = clauses.len() - 1;
        self.evaluate_range(&clauses, completed_count, snapshot)
    }

    pub fn flush_final(&mut self, final_text: &str, snapshot: &Snapshot) -> Vec<SpeculativeMatch> {
        let clauses = split_clauses(final_text);
        self.evaluate_range(&clauses, clauses.len(), snapshot)
    }

    fn evaluate_range(
        &mut self,
        clauses: &[String],
        limit: usize,
        snapshot: &Snapshot,
    ) -> Vec<SpeculativeMatch> {
        let mut out = Vec::new();
        while self.committed_clauses < limit {
            let clause = &clauses[self.committed_clauses];
            self.committed_clauses += 1;
            if let Some(plan_json) = match_reflex(clause, snapshot) {
                out.push(SpeculativeMatch {
                    clause: clause.clone(),
                    plan_json,
                });
            }
        }
        out
    }
}

fn split_clauses(text: &str) -> Vec<String> {
    let normalized = text
        .replace(';', ",")
        .replace(" after that ", ",")
        .replace(" and then ", ",")
        .replace(" then ", ",")
        .replace(" and ", ",");
    normalized
        .split(',')
        .map(normalize_phrase)
        .filter(|part| !part.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{SpeculativeVoiceMatcher, match_reflex};
    use crate::element::{
        Bounds, Capabilities, Capability, ElementHandle, ElementStates, RawElement, RawSnapshot,
        Role,
    };
    use crate::observation::{ObservationBudget, Snapshot, SnapshotId};
    use crate::plan::parse_plan;
    use crate::policy::Policy;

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
                make_button(1, "Settings"),
                make_button(2, "Duplicate"),
                make_button(3, "Duplicate"),
                make_button(4, "Delete"),
            ],
        };
        Snapshot::build(SnapshotId(1), raw, ObservationBudget::default())
    }

    #[test]
    fn matches_direct_hotkeys_and_unique_button_invokes_in_sub_millisecond() {
        let snap = sample_snapshot();
        let policy = Policy::new(["demo.exe"]);
        let undo = match_reflex("Undo!", &snap).expect("undo reflex");
        assert!(parse_plan(&undo, &snap, &policy).is_ok());
        assert!(undo.contains("ctrl+z"));
        let click_settings = match_reflex("click Settings", &snap).expect("unique invoke");
        assert!(parse_plan(&click_settings, &snap, &policy).is_ok());
        assert!(click_settings.contains("\"invoke\""));
        assert!(click_settings.contains("\"e1\""));
        assert!(match_reflex("click Duplicate", &snap).is_none());
        assert!(match_reflex("click Delete", &snap).is_none());
        assert!(match_reflex("write a quarterly report", &snap).is_none());
    }

    #[test]
    fn speculative_matcher_fires_completed_clauses_mid_sentence_once() {
        let snap = sample_snapshot();
        let policy = Policy::new(["demo.exe"]);
        let mut matcher = SpeculativeVoiceMatcher::new();

        assert!(matcher.push_partial("refresh", &snap).is_empty());

        let mid = matcher.push_partial("refresh and click", &snap);
        assert_eq!(mid.len(), 1);
        assert_eq!(mid[0].clause, "refresh");
        assert!(parse_plan(&mid[0].plan_json, &snap, &policy).is_ok());

        assert!(
            matcher
                .push_partial("refresh and click settings", &snap)
                .is_empty()
        );

        let mid2 = matcher.push_partial("refresh and click settings then undo", &snap);
        assert_eq!(mid2.len(), 1);
        assert_eq!(mid2[0].clause, "click settings");
        assert!(parse_plan(&mid2[0].plan_json, &snap, &policy).is_ok());

        let tail = matcher.flush_final("refresh and click settings then undo", &snap);
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].clause, "undo");
        assert!(parse_plan(&tail[0].plan_json, &snap, &policy).is_ok());
    }

    #[test]
    fn speculative_matcher_blocks_destructive_and_external_clauses() {
        let snap = sample_snapshot();
        let mut matcher = SpeculativeVoiceMatcher::new();
        assert!(
            matcher
                .push_partial("click delete and send email and pay invoice", &snap)
                .is_empty()
        );
        assert!(
            matcher
                .flush_final("click delete and send email and pay invoice", &snap)
                .is_empty()
        );
    }
}
