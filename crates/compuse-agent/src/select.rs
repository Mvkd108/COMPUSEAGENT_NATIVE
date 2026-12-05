use crate::element::{Capability, Role};
use crate::observation::{ElementRef, Snapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionBudget {
    pub max_elements: usize,
    pub min_elements_to_select: usize,
}

impl Default for SelectionBudget {
    fn default() -> Self {
        Self {
            max_elements: 60,
            min_elements_to_select: 80,
        }
    }
}

const STOP_WORDS: [&str; 24] = [
    "the", "a", "an", "to", "of", "in", "on", "and", "or", "for", "with", "into", "then", "it",
    "is", "be", "as", "at", "by", "from", "this", "that", "my", "your",
];

fn strip_suffix_ignore_case<'a>(word: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = word.len().checked_sub(suffix.len())?;
    (word.is_char_boundary(cut) && word[cut..].eq_ignore_ascii_case(suffix)).then(|| &word[..cut])
}

fn stem(word: &str) -> &str {
    if word.len() > 4 {
        strip_suffix_ignore_case(word, "ing")
            .or_else(|| strip_suffix_ignore_case(word, "es"))
            .or_else(|| strip_suffix_ignore_case(word, "s"))
            .unwrap_or(word)
    } else {
        word
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.len() > 1)
        .filter(|word| {
            !STOP_WORDS
                .iter()
                .any(|stop| stop.eq_ignore_ascii_case(word))
        })
        .map(stem)
}

fn terms(text: &str) -> Vec<String> {
    let mut out: Vec<String> = words(text).map(str::to_lowercase).collect();
    out.sort();
    out.dedup();
    out
}

fn overlap(query: &[String], text: &str) -> usize {
    words(text)
        .filter(|word| query.iter().any(|term| term.eq_ignore_ascii_case(word)))
        .count()
}

pub fn score_elements(snapshot: &Snapshot, task: &str, recent: &[ElementRef]) -> Vec<i32> {
    let query = terms(task);
    let wants_typing = ["type", "enter", "write", "search", "fill", "rename", "set"]
        .iter()
        .any(|verb| query.iter().any(|term| term == verb));
    let elements = snapshot.elements();
    let mut previous_hits = 0;
    let mut previous_depth = None;
    elements
        .iter()
        .map(|element| {
            let raw = &element.raw;
            let mut score = 0;
            let name_hits = overlap(&query, &raw.name);
            let value_hits = if raw.is_password {
                0
            } else {
                raw.value
                    .as_deref()
                    .map_or(0, |value| overlap(&query, value))
            };
            let hits = i32::try_from(name_hits + value_hits).unwrap_or(i32::MAX / 8);
            score += 6 * hits;
            if previous_depth == Some(raw.depth) {
                score += 3 * previous_hits;
            }
            previous_hits = hits;
            previous_depth = Some(raw.depth);
            if !raw.capabilities.is_empty() {
                score += 1;
            }
            if raw.states.focused {
                score += 4;
            }
            if recent.contains(&element.reference) {
                score += 3;
            }
            if wants_typing && raw.capabilities.contains(Capability::SetValue) {
                score += 2;
            }
            if matches!(raw.role, Role::Heading | Role::TabItem | Role::MenuItem) && name_hits > 0 {
                score += 1;
            }
            if raw.capabilities.contains(Capability::Navigate) {
                score += 3;
            }
            score
        })
        .collect()
}

pub fn select_elements(
    snapshot: &Snapshot,
    task: &str,
    recent: &[ElementRef],
    budget: SelectionBudget,
) -> Option<Vec<bool>> {
    let elements = snapshot.elements();
    if elements.len() < budget.min_elements_to_select.max(budget.max_elements + 1) {
        return None;
    }
    let scores = score_elements(snapshot, task, recent);
    let mut order: Vec<usize> = (0..elements.len()).collect();
    order.sort_by_key(|index| (std::cmp::Reverse(scores[*index]), *index));
    let mut keep = vec![false; elements.len()];
    let mut kept = 0;
    for index in order {
        if kept >= budget.max_elements {
            break;
        }
        if !keep[index] {
            keep[index] = true;
            kept += 1;
        }
        let mut depth = elements[index].raw.depth;
        for ancestor in (0..index).rev() {
            if depth == 0 {
                break;
            }
            if elements[ancestor].raw.depth < depth {
                depth = elements[ancestor].raw.depth;
                if !keep[ancestor] {
                    keep[ancestor] = true;
                    kept += 1;
                }
            }
        }
    }
    Some(keep)
}
