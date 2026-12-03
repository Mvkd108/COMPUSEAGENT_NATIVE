use crate::event::{SessionState, reason_text};

const APPROVAL_CUES: [&str; 8] = [
    "(y/n)",
    "[y/n]",
    "do you want to",
    "allow this",
    "approve",
    "proceed?",
    "yes, and don't ask",
    "press enter to confirm",
];

const FAILURE_CUES: [&str; 5] = [
    "error:",
    "error[",
    "failed",
    "panicked",
    "traceback (most recent call last)",
];

pub fn classify_screen(text: &str) -> Option<(SessionState, String)> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let tail = &lines[lines.len().saturating_sub(12)..];
    if let Some(line) = tail.iter().rev().find(|line| {
        let lower = line.to_lowercase();
        APPROVAL_CUES.iter().any(|cue| lower.contains(cue))
    }) {
        return Some((SessionState::NeedsApproval, reason_text(line)));
    }
    let last = tail.last()?;
    if last.ends_with('?') {
        return Some((SessionState::NeedsInput, reason_text(last)));
    }
    let recent = &tail[tail.len().saturating_sub(3)..];
    recent
        .iter()
        .rev()
        .find(|line| {
            let lower = line.to_lowercase();
            FAILURE_CUES.iter().any(|cue| lower.contains(cue))
        })
        .map(|line| (SessionState::Failed, reason_text(line)))
}
