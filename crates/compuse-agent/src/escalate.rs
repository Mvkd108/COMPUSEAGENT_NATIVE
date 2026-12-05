use crate::engine::{Planner, PlannerError};
use crate::request::{PlannerReply, PlannerRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Escalation {
    Rejected,
    GaveUp,
    ClaimedDoneEarly,
    NoEffect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EscalationStats {
    pub cheap_calls: usize,
    pub frontier_calls: usize,
    pub escalations: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    Cheap,
    Frontier,
}

pub struct EscalatingPlanner<C, F> {
    cheap: C,
    frontier: F,
    last: Option<Tier>,
    pending: bool,
    sticky_after: usize,
    stats: EscalationStats,
}

impl<C: Planner, F: Planner> EscalatingPlanner<C, F> {
    pub fn new(cheap: C, frontier: F) -> Self {
        Self {
            cheap,
            frontier,
            last: None,
            pending: false,
            sticky_after: 2,
            stats: EscalationStats::default(),
        }
    }

    pub fn with_sticky_after(mut self, escalations: usize) -> Self {
        self.sticky_after = escalations;
        self
    }

    fn on_frontier(&self) -> bool {
        self.pending || self.stats.escalations >= self.sticky_after
    }
}

impl<C: Planner, F: Planner> Planner for EscalatingPlanner<C, F> {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        if self.on_frontier() {
            self.pending = false;
            self.last = Some(Tier::Frontier);
            self.stats.frontier_calls += 1;
            return self.frontier.plan(request);
        }
        self.last = Some(Tier::Cheap);
        self.stats.cheap_calls += 1;
        match self.cheap.plan(request) {
            Ok(reply) => Ok(reply),
            Err(_) => {
                self.stats.escalations += 1;
                self.last = Some(Tier::Frontier);
                self.stats.frontier_calls += 1;
                self.frontier.plan(request)
            }
        }
    }

    fn escalate(&mut self, _: Escalation) -> bool {
        if self.last != Some(Tier::Cheap) || self.pending {
            return false;
        }
        self.pending = true;
        self.stats.escalations += 1;
        true
    }

    fn escalation_stats(&self) -> Option<EscalationStats> {
        Some(self.stats)
    }
}
