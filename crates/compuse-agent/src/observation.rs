use std::fmt::{self, Write};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::element::{ElementHandle, RawElement, RawSnapshot, Role};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SnapshotId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementRef(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservationBudget {
    pub max_elements: usize,
    pub max_name_chars: usize,
    pub max_value_chars: usize,
}

impl Default for ObservationBudget {
    fn default() -> Self {
        Self {
            max_elements: 400,
            max_name_chars: 120,
            max_value_chars: 200,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub reference: ElementRef,
    pub raw: RawElement,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    id: SnapshotId,
    application: String,
    elements: Vec<Element>,
    dropped: usize,
    fingerprint: u64,
    budget: ObservationBudget,
}

impl Snapshot {
    pub fn build(id: SnapshotId, raw: RawSnapshot, budget: ObservationBudget) -> Self {
        let total = raw.elements.len();
        let relevant: Vec<RawElement> = raw
            .elements
            .into_iter()
            .filter(|element| {
                !element.capabilities.is_empty()
                    || !element.name.trim().is_empty()
                    || (element.role == Role::Text
                        && !element.is_password
                        && element
                            .value
                            .as_deref()
                            .is_some_and(|value| !value.trim().is_empty()))
            })
            .collect();
        let interactive = relevant
            .iter()
            .filter(|element| !element.capabilities.is_empty())
            .count();
        let named_slots = budget.max_elements.saturating_sub(interactive);
        let mut named_seen = 0;
        let mut interactive_seen = 0;
        let kept: Vec<RawElement> = relevant
            .into_iter()
            .filter(|element| {
                if element.capabilities.is_empty() {
                    named_seen += 1;
                    named_seen <= named_slots
                } else {
                    interactive_seen += 1;
                    interactive_seen <= budget.max_elements
                }
            })
            .collect();
        let dropped = total - kept.len();
        let elements: Vec<Element> = kept
            .into_iter()
            .zip(1..)
            .map(|(raw, number)| Element {
                reference: ElementRef(number),
                raw,
            })
            .collect();
        let mut hasher = DefaultHasher::new();
        raw.application.hash(&mut hasher);
        dropped.hash(&mut hasher);
        for element in &elements {
            let raw = &element.raw;
            (
                &raw.handle,
                raw.role,
                &raw.name,
                &raw.value,
                raw.is_password,
                raw.states,
            )
                .hash(&mut hasher);
        }
        Self {
            id,
            application: raw.application,
            elements,
            dropped,
            fingerprint: hasher.finish(),
            budget,
        }
    }

    pub fn id(&self) -> SnapshotId {
        self.id
    }

    pub fn application(&self) -> &str {
        &self.application
    }

    pub fn elements(&self) -> &[Element] {
        &self.elements
    }

    pub fn dropped(&self) -> usize {
        self.dropped
    }

    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    pub fn element(&self, reference: ElementRef) -> Option<&Element> {
        let index = usize::try_from(reference.0).ok()?.checked_sub(1)?;
        self.elements.get(index)
    }

    pub fn find_by_handle(&self, handle: &ElementHandle) -> Option<&Element> {
        self.elements
            .iter()
            .find(|element| &element.raw.handle == handle)
    }

    pub fn render_into(&self, output: &mut String) {
        let _ = writeln!(
            output,
            "snapshot {} app {} elements {} dropped {}",
            self.id,
            escape(&self.application, self.budget.max_name_chars),
            self.elements.len(),
            self.dropped
        );
        for element in &self.elements {
            self.render_element(element, output);
        }
    }

    pub fn render_selected_into(&self, query: &str, max_elements: usize, output: &mut String) {
        if self.elements.len() <= max_elements || max_elements == 0 {
            self.render_into(output);
            return;
        }
        let tokens = query_tokens(query);
        let mut scored: Vec<(u32, usize)> = self
            .elements
            .iter()
            .enumerate()
            .map(|(index, element)| (score_element(element, index, &tokens), index))
            .collect();
        scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut selected = vec![false; self.elements.len()];
        for &(_, index) in scored.iter().take(max_elements) {
            selected[index] = true;
        }
        let _ = writeln!(
            output,
            "snapshot {} app {} elements {} dropped {} shown {}",
            self.id,
            escape(&self.application, self.budget.max_name_chars),
            self.elements.len(),
            self.dropped,
            max_elements
        );
        let mut omitted = 0usize;
        for (index, element) in self.elements.iter().enumerate() {
            if selected[index] {
                if omitted > 0 {
                    let _ = writeln!(output, "... ({omitted} elements omitted)");
                    omitted = 0;
                }
                self.render_element(element, output);
            } else {
                omitted += 1;
            }
        }
        if omitted > 0 {
            let _ = writeln!(output, "... ({omitted} elements omitted)");
        }
    }

    fn render_element(&self, element: &Element, output: &mut String) {
        let raw = &element.raw;
        for _ in 0..raw.depth.min(32) {
            output.push(' ');
        }
        let _ = write!(output, "{} {}", element.reference, raw.role.as_str());
        if raw.is_password {
            output.push_str(" password");
        } else {
            if !raw.name.is_empty() {
                output.push(' ');
                output.push_str(&escape(&raw.name, self.budget.max_name_chars));
            }
            if let Some(value) = &raw.value {
                output.push_str(" value=");
                output.push_str(&escape(value, self.budget.max_value_chars));
            }
        }
        let states = &raw.states;
        let flags = [
            (!states.enabled, "disabled"),
            (states.focused, "focused"),
            (states.checked == Some(true), "checked"),
            (states.checked == Some(false), "unchecked"),
            (states.expanded == Some(true), "expanded"),
            (states.expanded == Some(false), "collapsed"),
            (states.selected == Some(true), "selected"),
        ];
        let mut separator = " [";
        for (active, flag) in flags {
            if active {
                output.push_str(separator);
                output.push_str(flag);
                separator = ",";
            }
        }
        if separator == "," {
            output.push(']');
        }
        let mut separator = " {";
        for capability in raw.capabilities.iter() {
            output.push_str(separator);
            output.push_str(capability.as_str());
            separator = ",";
        }
        if separator == "," {
            output.push('}');
        }
        output.push('\n');
    }

    pub fn render(&self) -> String {
        let mut output = String::with_capacity(64 + self.elements.len() * 48);
        self.render_into(&mut output);
        output
    }
}

const STOP_WORDS: [&str; 12] = [
    "the", "and", "for", "with", "that", "this", "from", "into", "then", "when", "was", "are",
];

fn query_tokens(query: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for part in query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| part.len() >= 2)
    {
        let lower = part.to_lowercase();
        if !STOP_WORDS.contains(&lower.as_str()) && !tokens.contains(&lower) {
            tokens.push(lower);
        }
    }
    tokens
}

fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

fn score_element(element: &Element, index: usize, tokens: &[String]) -> u32 {
    let raw = &element.raw;
    let mut score = 0u32;
    if raw.states.focused {
        score += 100;
    }
    if index < 8 {
        score += 60;
    }
    if !raw.capabilities.is_empty() {
        score += 15;
    }
    if raw.value.is_some() {
        score += 10;
    }
    if !raw.is_password {
        for token in tokens {
            if contains_ascii_ci(&raw.name, token)
                || raw
                    .value
                    .as_deref()
                    .is_some_and(|value| contains_ascii_ci(value, token))
                || raw
                    .automation_id
                    .as_deref()
                    .is_some_and(|id| contains_ascii_ci(id, token))
            {
                score += 50;
            }
        }
    }
    score
}

pub(crate) fn escape(text: &str, max_chars: usize) -> String {
    let truncated: String = text.chars().take(max_chars).collect();
    serde_json::to_string(&truncated).unwrap_or_else(|_| String::from("\"\""))
}

impl fmt::Display for SnapshotId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "s{}", self.0)
    }
}

impl fmt::Display for ElementRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "e{}", self.0)
    }
}

impl ElementRef {
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('e')?;
        if digits.is_empty()
            || digits.starts_with('0')
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        digits.parse().ok().map(Self)
    }
}

impl SnapshotId {
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('s')?;
        if digits.is_empty()
            || (digits.len() > 1 && digits.starts_with('0'))
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        digits.parse().ok().map(Self)
    }
}
