use std::collections::HashMap;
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

#[derive(Clone, Debug, Default)]
pub struct StableRefs {
    by_handle: HashMap<ElementHandle, u32>,
    next: u32,
}

impl StableRefs {
    fn reference(&mut self, handle: &ElementHandle) -> ElementRef {
        if let Some(number) = self.by_handle.get(handle) {
            return ElementRef(*number);
        }
        self.next += 1;
        self.by_handle.insert(handle.clone(), self.next);
        ElementRef(self.next)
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
        Self::build_with(id, raw, budget, None)
    }

    pub fn build_with(
        id: SnapshotId,
        raw: RawSnapshot,
        budget: ObservationBudget,
        mut stable: Option<&mut StableRefs>,
    ) -> Self {
        let total = raw.elements.len();
        let relevant: Vec<RawElement> = raw
            .elements
            .into_iter()
            .filter(|element| !element.capabilities.is_empty() || !element.name.trim().is_empty())
            .map(|mut element| {
                if element.is_payment_card_field() {
                    element.is_password = true;
                    element.value = None;
                }
                element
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
                reference: match stable.as_deref_mut() {
                    Some(refs) => refs.reference(&raw.handle),
                    None => ElementRef(number),
                },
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
        match self.elements.get(index) {
            Some(element) if element.reference == reference => Some(element),
            _ => self
                .elements
                .iter()
                .find(|element| element.reference == reference),
        }
    }

    pub fn find_by_handle(&self, handle: &ElementHandle) -> Option<&Element> {
        self.elements
            .iter()
            .find(|element| &element.raw.handle == handle)
    }

    pub fn render_into(&self, output: &mut String) {
        output.push_str(&self.header());
        output.push('\n');
        for element in &self.elements {
            self.render_element(element, output);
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

    fn header(&self) -> String {
        format!(
            "snapshot {} app {} elements {} dropped {}",
            self.id,
            escape(&self.application, self.budget.max_name_chars),
            self.elements.len(),
            self.dropped
        )
    }

    fn element_line(&self, element: &Element) -> String {
        let mut line = String::with_capacity(64);
        self.render_element(element, &mut line);
        line.pop();
        line
    }

    pub fn render_changes_into(&self, previous: &Snapshot, output: &mut String) -> bool {
        if previous.application != self.application {
            return false;
        }
        let before: HashMap<ElementRef, (usize, String)> = previous
            .elements
            .iter()
            .enumerate()
            .map(|(index, element)| (element.reference, (index, previous.element_line(element))))
            .collect();
        let mut changes = String::new();
        let mut last_kept = None;
        let mut present = std::collections::HashSet::with_capacity(self.elements.len());
        let mut anchor: Option<ElementRef> = None;
        for element in &self.elements {
            present.insert(element.reference);
            let line = self.element_line(element);
            match before.get(&element.reference) {
                Some((index, old)) if *old == line => {
                    if last_kept.is_some_and(|last| last >= *index) {
                        return false;
                    }
                    last_kept = Some(*index);
                }
                _ => match anchor {
                    Some(reference) => {
                        let _ = writeln!(changes, "+ after {reference}: {line}");
                    }
                    None => {
                        let _ = writeln!(changes, "+ first: {line}");
                    }
                },
            }
            anchor = Some(element.reference);
        }
        let mut removed = String::new();
        for element in &previous.elements {
            if !present.contains(&element.reference) {
                let _ = writeln!(removed, "- {}", element.reference);
            }
        }
        let header = format!(
            "{} changes since {} (refs keep their meaning; elements not listed are unchanged):\n",
            self.header(),
            previous.id
        );
        let full_len = self.render().len();
        if header.len() + removed.len() + changes.len() >= full_len {
            return false;
        }
        output.push_str(&header);
        output.push_str(&removed);
        output.push_str(&changes);
        true
    }

    pub fn render_selected_into(&self, keep: &[bool], output: &mut String) {
        output.push_str(&self.header());
        output.push_str(" (some elements hidden; act {\"do\":\"show\",\"ref\":\"eN\"} on a hidden marker to see everything)\n");
        let mut hidden: Option<(usize, &Element)> = None;
        let flush = |hidden: &mut Option<(usize, &Element)>, output: &mut String| {
            if let Some((count, first)) = hidden.take() {
                for _ in 0..first.raw.depth.min(32) {
                    output.push(' ');
                }
                let _ = writeln!(output, "{} … {count} hidden", first.reference);
            }
        };
        for (index, element) in self.elements.iter().enumerate() {
            if keep.get(index).copied().unwrap_or(true) {
                flush(&mut hidden, output);
                self.render_element(element, output);
            } else {
                match hidden.as_mut() {
                    Some((count, _)) => *count += 1,
                    None => hidden = Some((1, element)),
                }
            }
        }
        flush(&mut hidden, output);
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
