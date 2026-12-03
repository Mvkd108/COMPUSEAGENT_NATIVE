use std::collections::{BTreeSet, VecDeque};

use serde::Serialize;

use crate::time::{DAY_MS, HOUR_MS, MINUTE_MS};
use crate::world::{Item, ItemKind, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttentionPolicy {
    pub max_interruptions_per_hour: usize,
    pub question_unanswered_ms: u64,
    pub reminder_lead_ms: u64,
    pub cooldown_ms: u64,
}

impl Default for AttentionPolicy {
    fn default() -> Self {
        Self {
            max_interruptions_per_hour: 3,
            question_unanswered_ms: 4 * HOUR_MS,
            reminder_lead_ms: DAY_MS,
            cooldown_ms: 3 * HOUR_MS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InterventionKind {
    Interrupt,
    WhileYouAreHere,
    Queue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Offer {
    Delegate,
    Draft,
    Open,
    Snooze,
    Dismiss,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Intervention {
    pub item: u64,
    pub kind: InterventionKind,
    pub message: String,
    pub offers: Vec<Offer>,
}

#[derive(Debug, Default)]
pub struct Attention {
    policy: AttentionPolicy,
    interruptions: VecDeque<u64>,
    queued: BTreeSet<u64>,
}

fn relative(due_ms: u64, now_ms: u64) -> String {
    if due_ms <= now_ms {
        let late = now_ms - due_ms;
        return if late < HOUR_MS {
            "due now".to_owned()
        } else {
            format!("overdue by {}h", late / HOUR_MS)
        };
    }
    let ahead = due_ms - now_ms;
    match ahead {
        0..MINUTE_MS => "due now".to_owned(),
        MINUTE_MS..HOUR_MS => format!("due in {} min", ahead / MINUTE_MS),
        HOUR_MS..DAY_MS => format!("due in {}h", ahead / HOUR_MS),
        _ => format!("due in {} days", ahead.div_ceil(DAY_MS)),
    }
}

fn who(item: &Item) -> String {
    item.counterpart.clone().unwrap_or_else(|| item.app.clone())
}

fn priority(item: &Item) -> (ItemKind, u64) {
    (item.kind, item.due_ms.unwrap_or(u64::MAX))
}

impl Attention {
    pub fn new(policy: AttentionPolicy) -> Self {
        Self {
            policy,
            interruptions: VecDeque::new(),
            queued: BTreeSet::new(),
        }
    }

    fn budget_left(&mut self, now_ms: u64) -> bool {
        while self
            .interruptions
            .front()
            .is_some_and(|at| now_ms.saturating_sub(*at) >= HOUR_MS)
        {
            self.interruptions.pop_front();
        }
        self.interruptions.len() < self.policy.max_interruptions_per_hour
    }

    fn cooled(&self, item: &Item, now_ms: u64) -> bool {
        item.last_surfaced_ms
            .is_none_or(|at| now_ms.saturating_sub(at) >= self.policy.cooldown_ms)
    }

    fn urgent(&self, item: &Item, world: &World, now_ms: u64) -> Option<String> {
        match item.kind {
            ItemKind::SecurityAlert if item.last_surfaced_ms.is_none() => {
                Some(format!("Security: {}", item.summary))
            }
            ItemKind::Failure if item.last_surfaced_ms.is_none() => {
                Some(format!("{} reported a failure: {}", item.app, item.summary))
            }
            ItemKind::Request | ItemKind::Commitment | ItemKind::Deadline => {
                let due = item.due_ms?;
                let lead = self
                    .policy
                    .reminder_lead_ms
                    .max(due.saturating_sub(item.created_ms) / 4);
                let near = due <= now_ms + lead;
                let idle = item
                    .last_progress_ms
                    .is_none_or(|at| now_ms.saturating_sub(at) >= DAY_MS);
                (near && idle).then(|| {
                    let lead = match item.kind {
                        ItemKind::Request => format!("{} asked: {}", who(item), item.summary),
                        ItemKind::Commitment => {
                            format!("You promised {}: {}", who(item), item.summary)
                        }
                        _ => item.summary.clone(),
                    };
                    let progress =
                        if item.last_progress_ms.is_none() && item.kind != ItemKind::Deadline {
                            " Nothing has happened on it yet."
                        } else {
                            ""
                        };
                    format!("{lead} ({}).{progress}", relative(due, now_ms))
                })
            }
            ItemKind::Question => {
                let thread = world.thread(&item.app, &item.container);
                let unanswered = thread
                    .is_none_or(|thread| thread.last_user_ms.is_none_or(|at| at < item.created_ms));
                let waited = now_ms.saturating_sub(item.created_ms);
                (unanswered && waited >= self.policy.question_unanswered_ms).then(|| {
                    format!(
                        "{} asked {}h ago and is still waiting: {}",
                        who(item),
                        waited / HOUR_MS,
                        item.summary
                    )
                })
            }
            _ => None,
        }
    }

    fn offers(item: &Item) -> Vec<Offer> {
        match item.kind {
            ItemKind::Request | ItemKind::Commitment => {
                vec![Offer::Delegate, Offer::Open, Offer::Snooze, Offer::Dismiss]
            }
            ItemKind::Question => vec![Offer::Draft, Offer::Open, Offer::Snooze, Offer::Dismiss],
            ItemKind::Failure => vec![Offer::Delegate, Offer::Open, Offer::Dismiss],
            ItemKind::SecurityAlert => vec![Offer::Open, Offer::Dismiss],
            ItemKind::Deadline => vec![Offer::Delegate, Offer::Open, Offer::Snooze, Offer::Dismiss],
        }
    }

    pub fn review(
        &mut self,
        world: &mut World,
        now_ms: u64,
        focus: Option<(&str, &str)>,
    ) -> Vec<Intervention> {
        let mut candidates: Vec<Item> = world.open_items(now_ms).cloned().collect();
        candidates.sort_by_key(priority);
        let mut out = Vec::new();
        for item in candidates {
            if !self.cooled(&item, now_ms) {
                continue;
            }
            if let Some(message) = self.urgent(&item, world, now_ms) {
                let bypass = item.kind == ItemKind::SecurityAlert;
                let kind = if bypass || self.budget_left(now_ms) {
                    if !bypass {
                        self.interruptions.push_back(now_ms);
                    }
                    InterventionKind::Interrupt
                } else {
                    InterventionKind::Queue
                };
                world.mark_surfaced(item.id, now_ms);
                self.queued.insert(item.id);
                out.push(Intervention {
                    item: item.id,
                    kind,
                    message,
                    offers: Self::offers(&item),
                });
                continue;
            }
            let here = focus
                .is_some_and(|(app, container)| app == item.app && container == item.container);
            if here
                && item
                    .last_surfaced_ms
                    .is_none_or(|at| now_ms.saturating_sub(at) >= HOUR_MS)
            {
                world.mark_surfaced(item.id, now_ms);
                self.queued.insert(item.id);
                out.push(Intervention {
                    item: item.id,
                    kind: InterventionKind::WhileYouAreHere,
                    message: format!("While you're here: {}", item.summary),
                    offers: Self::offers(&item),
                });
                continue;
            }
            if self.queued.insert(item.id) {
                let due = item
                    .due_ms
                    .map(|due| format!(" ({})", relative(due, now_ms)))
                    .unwrap_or_default();
                out.push(Intervention {
                    item: item.id,
                    kind: InterventionKind::Queue,
                    message: format!("Noted from {}: {}{due}", who(&item), item.summary),
                    offers: Self::offers(&item),
                });
            }
        }
        out
    }
}
