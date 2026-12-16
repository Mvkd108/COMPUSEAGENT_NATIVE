use std::sync::{Arc, Mutex};

use crate::engine::{Planner, PlannerError};
use crate::request::{PlannerReply, PlannerRequest};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EscalationStats {
    pub cheap_calls: usize,
    pub frontier_calls: usize,
    pub escalations: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EscalationPolicy {
    pub escalate_on_history_failure: bool,
    pub escalate_on_give_up: bool,
    pub escalate_on_vision: bool,
    pub escalate_after_cheap_steps: Option<usize>,
}

impl Default for EscalationPolicy {
    fn default() -> Self {
        Self {
            escalate_on_history_failure: true,
            escalate_on_give_up: true,
            escalate_on_vision: true,
            escalate_after_cheap_steps: Some(8),
        }
    }
}

pub struct EscalatingPlanner<C, F> {
    cheap: C,
    frontier: F,
    policy: EscalationPolicy,
    stats: Arc<Mutex<EscalationStats>>,
    cheap_steps: usize,
}

impl<C, F> EscalatingPlanner<C, F> {
    pub fn new(cheap: C, frontier: F, policy: EscalationPolicy) -> Self {
        Self {
            cheap,
            frontier,
            policy,
            stats: Arc::new(Mutex::new(EscalationStats::default())),
            cheap_steps: 0,
        }
    }

    pub fn stats_handle(&self) -> Arc<Mutex<EscalationStats>> {
        Arc::clone(&self.stats)
    }

    pub fn stats(&self) -> EscalationStats {
        self.stats.lock().map(|guard| *guard).unwrap_or_default()
    }

    fn record_cheap(&self) {
        if let Ok(mut guard) = self.stats.lock() {
            guard.cheap_calls += 1;
        }
    }

    fn record_frontier(&self, escalated: bool) {
        if let Ok(mut guard) = self.stats.lock() {
            guard.frontier_calls += 1;
            if escalated {
                guard.escalations += 1;
            }
        }
    }
}

fn history_has_problem(request: &PlannerRequest) -> bool {
    let Some(history_start) = request.text.find("\nhistory:\n") else {
        return false;
    };
    let rest = &request.text[history_start..];
    let section = rest
        .find("\nobservation:\n")
        .map_or(rest, |end| &rest[..end]);
    section.contains("rejected")
        || section.contains("failed")
        || section.contains("no observed change")
}

fn reply_looks_unusable(reply: &PlannerReply, escalate_on_give_up: bool) -> bool {
    let trimmed = reply.text.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return true;
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return true;
    };
    let Some(status) = value.get("status").and_then(serde_json::Value::as_str) else {
        return true;
    };
    if escalate_on_give_up && status == "give_up" {
        return true;
    }
    !matches!(status, "continue" | "done" | "give_up")
}

impl<C: Planner, F: Planner> Planner for EscalatingPlanner<C, F> {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let step_limit_hit = self
            .policy
            .escalate_after_cheap_steps
            .is_some_and(|limit| self.cheap_steps >= limit);
        let history_trouble =
            self.policy.escalate_on_history_failure && history_has_problem(request);
        let vision_request = self.policy.escalate_on_vision && request.image_data_url.is_some();

        if step_limit_hit || history_trouble || vision_request {
            self.record_frontier(true);
            return self.frontier.plan(request);
        }

        self.cheap_steps += 1;
        self.record_cheap();
        match self.cheap.plan(request) {
            Ok(reply) if !reply_looks_unusable(&reply, self.policy.escalate_on_give_up) => {
                Ok(reply)
            }
            _ => {
                self.record_frontier(true);
                self.frontier.plan(request)
            }
        }
    }
}
