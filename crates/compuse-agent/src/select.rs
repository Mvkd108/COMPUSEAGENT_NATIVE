use std::collections::{HashMap, HashSet};

use crate::element::{Capability, RawElement, Role};
use crate::observation::Snapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionPolicy {
    pub engage_above: usize,
    pub keep: usize,
}

impl Default for SelectionPolicy {
    fn default() -> Self {
        Self {
            engage_above: 60,
            keep: 30,
        }
    }
}

const STOPWORDS: [&str; 40] = [
    "a", "an", "the", "to", "of", "in", "on", "at", "for", "and", "or", "with", "by", "from",
    "into", "as", "is", "it", "this", "that", "my", "me", "i", "you", "your", "be", "then",
    "please", "can", "could", "would", "will", "should", "all", "its", "set", "make", "so", "do",
    "up",
];

fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2 && !STOPWORDS.contains(word))
        .map(str::to_owned)
        .collect()
}

fn quoted(task: &str) -> Vec<String> {
    task.split(['"', '\u{201c}', '\u{201d}'])
        .skip(1)
        .step_by(2)
        .map(|phrase| phrase.trim().to_lowercase())
        .filter(|phrase| !phrase.is_empty())
        .collect()
}

fn element_text(raw: &RawElement) -> String {
    let mut text = raw.name.to_lowercase();
    if let Some(value) = &raw.value {
        text.push(' ');
        text.push_str(&value.to_lowercase());
    }
    if let Some(id) = &raw.automation_id {
        text.push(' ');
        text.push_str(&id.to_lowercase());
    }
    text
}

fn shares_stem(a: &str, b: &str) -> bool {
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let shorter = a.chars().count().min(b.chars().count());
    shorter >= 4 && common >= 4.max(shorter.saturating_sub(2))
}

fn changed(raw: &RawElement, previous: Option<&Snapshot>) -> bool {
    previous.is_some_and(|previous| match previous.find_by_handle(&raw.handle) {
        Some(before) => {
            before.raw.name != raw.name
                || before.raw.value != raw.value
                || before.raw.states != raw.states
        }
        None => true,
    })
}

fn rail(raw: &RawElement) -> bool {
    raw.states.focused
        || raw.depth == 0
        || matches!(raw.role, Role::Heading)
        || raw.role == Role::Window
        || raw.capabilities.contains(Capability::Navigate)
}

fn prior(raw: &RawElement) -> f64 {
    let interactive = if raw.capabilities.is_empty() {
        0.0
    } else {
        0.3
    };
    let editable = if raw.capabilities.contains(Capability::SetValue) {
        0.3
    } else {
        0.0
    };
    interactive + editable
}

pub fn select(
    snapshot: &Snapshot,
    task: &str,
    policy: SelectionPolicy,
    previous: Option<&Snapshot>,
) -> Option<Vec<bool>> {
    let elements = snapshot.elements();
    if elements.len() <= policy.engage_above {
        return None;
    }
    let task_terms: HashSet<String> = terms(task).into_iter().collect();
    let phrases = quoted(task);
    let texts: Vec<String> = elements
        .iter()
        .map(|element| element_text(&element.raw))
        .collect();
    let element_terms: Vec<HashSet<String>> = texts
        .iter()
        .map(|text| terms(text).into_iter().collect())
        .collect();
    let mut frequency: HashMap<&str, usize> = HashMap::new();
    for set in &element_terms {
        for term in set {
            if task_terms.contains(term) {
                *frequency.entry(term.as_str()).or_insert(0) += 1;
            }
        }
    }
    let count = elements.len() as f64;
    let weight = |term: &str| {
        let seen = frequency.get(term).copied().unwrap_or(0) as f64;
        (1.0 + count / (1.0 + seen)).ln()
    };
    let scores: Vec<f64> = elements
        .iter()
        .zip(&element_terms)
        .zip(&texts)
        .map(|((element, set), text)| {
            let exact: f64 = set
                .iter()
                .filter(|term| task_terms.contains(*term))
                .map(|term| weight(term))
                .sum();
            let partial = task_terms
                .iter()
                .filter(|wanted| {
                    !set.contains(*wanted) && set.iter().any(|term| shares_stem(term, wanted))
                })
                .count() as f64
                * 0.5;
            let phrase = phrases
                .iter()
                .filter(|phrase| text.contains(phrase.as_str()))
                .count() as f64
                * 3.0;
            let lexical = exact + partial + phrase;
            if lexical > 0.0 {
                lexical + prior(&element.raw)
            } else {
                prior(&element.raw) * 0.1
            }
        })
        .collect();
    let mut shown: Vec<bool> = elements
        .iter()
        .map(|element| rail(&element.raw) || changed(&element.raw, previous))
        .collect();
    let mut ranked: Vec<usize> = (0..elements.len()).filter(|index| !shown[*index]).collect();
    ranked.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]).then(a.cmp(b)));
    for index in ranked.into_iter().take(policy.keep) {
        if scores[index] <= 0.0 {
            break;
        }
        shown[index] = true;
        let depth = elements[index].raw.depth;
        if let Some(parent) = (0..index)
            .rev()
            .find(|candidate| elements[*candidate].raw.depth < depth)
        {
            shown[parent] = true;
        }
    }
    Some(shown)
}
