use std::fmt::{self, Write};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::element::{ElementHandle, RawElement, RawSnapshot};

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

fn flush_hidden(output: &mut String, hidden: &mut usize, depth: u16) {
    if *hidden == 0 {
        return;
    }
    for _ in 0..depth.min(32) {
        output.push(' ');
    }
    let _ = writeln!(output, "\u{2026} {hidden} hidden");
    *hidden = 0;
}

impl Snapshot {
    pub fn build(id: SnapshotId, raw: RawSnapshot, budget: ObservationBudget) -> Self {
        let total = raw.elements.len();
        let relevant: Vec<RawElement> = raw
            .elements
            .into_iter()
            .filter(|element| !element.capabilities.is_empty() || !element.name.trim().is_empty())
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
            .map(|(mut raw, number)| {
                if raw.is_payment_card() {
                    raw.value = None;
                }
                Element {
                    reference: ElementRef(number),
                    raw,
                }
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
        self.render_selected_into(output, None);
    }

    pub fn render_selected_into(&self, output: &mut String, shown: Option<&[bool]>) {
        let visible = shown.map(|mask| mask.iter().filter(|shown| **shown).count());
        let _ = write!(
            output,
            "snapshot {} app {} elements {} dropped {}",
            self.id,
            escape(&self.application, self.budget.max_name_chars),
            self.elements.len(),
            self.dropped
        );
        match visible {
            Some(count) => {
                let _ = writeln!(output, " shown {count}");
            }
            None => output.push('\n'),
        }
        let mut hidden = 0usize;
        let mut hidden_depth = 0u16;
        for (index, element) in self.elements.iter().enumerate() {
            if shown.is_some_and(|mask| !mask.get(index).copied().unwrap_or(true)) {
                if hidden == 0 {
                    hidden_depth = element.raw.depth;
                }
                hidden += 1;
                continue;
            }
            flush_hidden(output, &mut hidden, hidden_depth);
            let raw = &element.raw;
            for _ in 0..raw.depth.min(32) {
                output.push(' ');
            }
            let _ = write!(output, "{} {}", element.reference, raw.role.as_str());
            if raw.is_password {
                output.push_str(" password");
            } else if raw.is_payment_card() {
                output.push_str(" card ");
                let label = match raw.automation_id.as_deref() {
                    Some(id) if raw.name.trim().is_empty() => id,
                    _ => raw.name.as_str(),
                };
                output.push_str(&escape(label, self.budget.max_name_chars));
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
        flush_hidden(output, &mut hidden, hidden_depth);
    }

    pub fn render(&self) -> String {
        let mut output = String::with_capacity(64 + self.elements.len() * 48);
        self.render_into(&mut output);
        output
    }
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
