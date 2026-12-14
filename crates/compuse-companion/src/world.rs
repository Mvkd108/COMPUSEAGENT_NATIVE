use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::detect::Proposal;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Screen,
    Notification,
    Hook,
    Mcp,
    FileSystem,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "who", content = "name")]
pub enum Author {
    User,
    Other(String),
    System,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "reference")]
pub enum Artifact {
    File(String),
    Link(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub at_ms: u64,
    pub source: SourceKind,
    pub app: String,
    pub container: String,
    pub author: Author,
    pub text: String,
    pub artifacts: Vec<Artifact>,
}

impl Observation {
    pub fn new(
        at_ms: u64,
        source: SourceKind,
        app: &str,
        container: &str,
        author: Author,
        text: &str,
    ) -> Self {
        Self {
            at_ms,
            source,
            app: app.to_owned(),
            container: container.to_owned(),
            author,
            text: compuse_switchboard::redact(text),
            artifacts: Vec::new(),
        }
    }

    pub fn with_artifact(mut self, artifact: Artifact) -> Self {
        self.artifacts.push(artifact);
        self
    }

    pub fn thread_key(&self) -> String {
        format!("{}\u{1f}{}", self.app, self.container)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    SecurityAlert,
    Failure,
    Request,
    Commitment,
    Question,
    Deadline,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "party", content = "name")]
pub enum Party {
    User,
    Someone(String),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum ItemStatus {
    Open,
    Snoozed { until_ms: u64 },
    Delegated { executor: String },
    Done { evidence: String, at_ms: u64 },
    Dismissed { at_ms: u64 },
}

impl ItemStatus {
    pub fn is_active(&self, now_ms: u64) -> bool {
        match self {
            Self::Open | Self::Delegated { .. } => true,
            Self::Snoozed { until_ms } => now_ms >= *until_ms,
            Self::Done { .. } | Self::Dismissed { .. } => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub kind: ItemKind,
    pub owner: Party,
    pub counterpart: Option<String>,
    pub summary: String,
    pub due_ms: Option<u64>,
    pub app: String,
    pub container: String,
    pub evidence: Vec<String>,
    pub artifacts: Vec<Artifact>,
    pub confidence: f32,
    pub status: ItemStatus,
    pub created_ms: u64,
    pub last_progress_ms: Option<u64>,
    pub last_surfaced_ms: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub app: String,
    pub container: String,
    pub participants: Vec<String>,
    pub last_user_ms: Option<u64>,
    pub last_other_ms: Option<u64>,
    pub recent_artifacts: Vec<(u64, Artifact)>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct World {
    items: BTreeMap<u64, Item>,
    threads: BTreeMap<String, Thread>,
    next_id: u64,
}

const ARTIFACT_WINDOW_MS: u64 = 10 * crate::time::MINUTE_MS;
const PARTIAL_DELIVERY_CUES: [&str; 7] = [
    "first cut",
    "draft",
    "wip",
    "work in progress",
    "only for now",
    "for now",
    "partial",
];
const FOLLOW_UP_CUES: [&str; 6] = [
    "any chance",
    "did you get a chance",
    "following up",
    "checking in",
    "any update",
    "have you looked",
];

fn same_place(item: &Item, observation: &Observation) -> bool {
    item.app == observation.app && item.container == observation.container
}

fn is_partial_delivery(text: &str) -> bool {
    let lower = text.to_lowercase();
    PARTIAL_DELIVERY_CUES.iter().any(|cue| lower.contains(cue))
}

fn is_follow_up(text: &str) -> bool {
    let lower = text.to_lowercase();
    FOLLOW_UP_CUES.iter().any(|cue| lower.contains(cue))
}

impl World {
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn item(&self, id: u64) -> Option<&Item> {
        self.items.get(&id)
    }

    pub fn thread(&self, app: &str, container: &str) -> Option<&Thread> {
        self.threads.get(&format!("{app}\u{1f}{container}"))
    }

    pub fn open_items(&self, now_ms: u64) -> impl Iterator<Item = &Item> {
        self.items
            .values()
            .filter(move |item| item.status.is_active(now_ms))
    }

    pub fn record(&mut self, observation: &Observation) {
        let thread = self
            .threads
            .entry(observation.thread_key())
            .or_insert_with(|| Thread {
                app: observation.app.clone(),
                container: observation.container.clone(),
                ..Thread::default()
            });
        match &observation.author {
            Author::User => thread.last_user_ms = Some(observation.at_ms),
            Author::Other(name) => {
                thread.last_other_ms = Some(observation.at_ms);
                let horizon = observation.at_ms.saturating_sub(ARTIFACT_WINDOW_MS);
                thread.recent_artifacts.retain(|(at, _)| *at >= horizon);
                for artifact in &observation.artifacts {
                    thread
                        .recent_artifacts
                        .push((observation.at_ms, artifact.clone()));
                }
                if !thread.participants.contains(name) {
                    thread.participants.push(name.clone());
                }
            }
            Author::System | Author::Unknown => {}
        }
        if observation.author == Author::User {
            self.close_by_user_activity(observation);
        }
    }

    fn close_by_user_activity(&mut self, observation: &Observation) {
        for item in self.items.values_mut() {
            if !same_place(item, observation)
                || observation.at_ms < item.created_ms
                || matches!(
                    item.status,
                    ItemStatus::Done { .. } | ItemStatus::Dismissed { .. }
                )
            {
                continue;
            }
            match item.kind {
                ItemKind::Question => {
                    item.status = ItemStatus::Done {
                        evidence: "you replied in the same conversation".to_owned(),
                        at_ms: observation.at_ms,
                    };
                }
                ItemKind::Commitment if !observation.artifacts.is_empty() => {
                    item.status = ItemStatus::Done {
                        evidence: "you sent a file or link in the same conversation".to_owned(),
                        at_ms: observation.at_ms,
                    };
                }
                ItemKind::Request if !observation.artifacts.is_empty() => {
                    if is_partial_delivery(&observation.text) {
                        item.last_progress_ms = Some(observation.at_ms);
                    } else {
                        item.status = ItemStatus::Done {
                            evidence: "you sent a file or link in the same conversation".to_owned(),
                            at_ms: observation.at_ms,
                        };
                    }
                }
                ItemKind::Request | ItemKind::Commitment => {
                    item.last_progress_ms = Some(observation.at_ms);
                }
                _ => {}
            }
        }
    }

    pub fn propose(&mut self, mut proposal: Proposal, observation: &Observation) -> Option<u64> {
        if proposal.kind == ItemKind::Question && is_follow_up(&observation.text) {
            let existing = self.items.values_mut().find(|item| {
                matches!(item.kind, ItemKind::Request | ItemKind::Commitment)
                    && same_place(item, observation)
                    && item.status.is_active(observation.at_ms)
            });
            if let Some(item) = existing {
                item.evidence.push(proposal.evidence);
                item.last_surfaced_ms = None;
                return None;
            }
        }
        let same_burst =
            |item: &Item| observation.at_ms.saturating_sub(item.created_ms) < ARTIFACT_WINDOW_MS;
        let conversational = matches!(proposal.kind, ItemKind::Commitment | ItemKind::Question);
        let duplicate = self.items.values_mut().find(|item| {
            item.kind == proposal.kind
                && same_place(item, observation)
                && item.status.is_active(observation.at_ms)
                && item.owner == proposal.owner
                && (conversational
                    || item.summary == proposal.summary
                    || (proposal.kind == ItemKind::Request && same_burst(item)))
        });
        if let Some(item) = duplicate {
            item.evidence.push(proposal.evidence);
            item.artifacts.extend(observation.artifacts.iter().cloned());
            if proposal.due_ms.is_some() {
                item.due_ms = proposal.due_ms;
            }
            return None;
        }
        if proposal.kind == ItemKind::Request && proposal.due_ms.is_none() {
            proposal.due_ms = self
                .items
                .values()
                .rev()
                .find(|item| {
                    item.kind == ItemKind::Request
                        && same_place(item, observation)
                        && item.status.is_active(observation.at_ms)
                        && item.due_ms.is_some()
                })
                .and_then(|item| item.due_ms);
        }
        let mut artifacts = observation.artifacts.clone();
        if let Some(thread) = self.threads.get(&observation.thread_key())
            && observation.author != Author::User
        {
            let horizon = observation.at_ms.saturating_sub(ARTIFACT_WINDOW_MS);
            for (at, artifact) in &thread.recent_artifacts {
                if *at >= horizon && !artifacts.contains(artifact) {
                    artifacts.push(artifact.clone());
                }
            }
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.insert(
            id,
            Item {
                id,
                kind: proposal.kind,
                owner: proposal.owner,
                counterpart: proposal.counterpart,
                summary: proposal.summary,
                due_ms: proposal.due_ms,
                app: observation.app.clone(),
                container: observation.container.clone(),
                evidence: vec![proposal.evidence],
                artifacts,
                confidence: proposal.confidence,
                status: ItemStatus::Open,
                created_ms: observation.at_ms,
                last_progress_ms: None,
                last_surfaced_ms: None,
            },
        );
        Some(id)
    }

    pub fn attach_artifacts(&mut self, observation: &Observation) {
        if observation.artifacts.is_empty() || observation.author == Author::User {
            return;
        }
        for item in self.items.values_mut() {
            if same_place(item, observation)
                && item.status.is_active(observation.at_ms)
                && observation.at_ms.saturating_sub(item.created_ms) < ARTIFACT_WINDOW_MS
            {
                for artifact in &observation.artifacts {
                    if !item.artifacts.contains(artifact) {
                        item.artifacts.push(artifact.clone());
                    }
                }
            }
        }
    }

    pub fn set_status(&mut self, id: u64, status: ItemStatus) -> bool {
        self.items
            .get_mut(&id)
            .map(|item| item.status = status)
            .is_some()
    }

    pub fn mark_surfaced(&mut self, id: u64, at_ms: u64) {
        if let Some(item) = self.items.get_mut(&id) {
            item.last_surfaced_ms = Some(at_ms);
        }
    }

    pub fn redacted_clone(&self) -> Self {
        let mut items = BTreeMap::new();
        for (&id, item) in &self.items {
            items.insert(
                id,
                Item {
                    summary: compuse_switchboard::redact(&item.summary),
                    evidence: item
                        .evidence
                        .iter()
                        .map(|line| compuse_switchboard::redact(line))
                        .collect(),
                    ..item.clone()
                },
            );
        }
        Self {
            items,
            threads: self.threads.clone(),
            next_id: self.next_id,
        }
    }
}
