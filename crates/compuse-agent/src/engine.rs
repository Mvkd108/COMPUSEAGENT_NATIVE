use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use compuse_contracts::{
    CorrelationId, FailureInfo, OperationResult, RefusalInfo, UtcInstant, VerificationEvidence,
    VerificationEvidenceKind,
};

use crate::element::{ElementHandle, RawElement, RawSnapshot, Role};
use crate::escalate::{Escalation, EscalationStats};
use crate::goal::{Goal, GoalCheck};
use crate::memory::{self, RecipeBook, RecipeStep, Replay};
use crate::observation::{ElementRef, ObservationBudget, Snapshot, SnapshotId, StableRefs};
use crate::plan::{Command, PlanStatus, ValidatedAction, parse_plan};
use crate::policy::{Policy, Risk, derive_risk};
use crate::receipt::{ActionRecord, ReceiptLog, TrackRecord, snapshot_digest};
use crate::request::{
    Exchange, PLANNER_CONTRACT, PLANNER_CONTRACT_WITH_TOOLS, PlannerReply, PlannerRequest,
    TokenUsage, build_followup, build_request_selected,
};
use crate::select::{SelectionBudget, select_elements};
use crate::tools::{MAX_TOOL_RESULT_CHARS, MAX_TOOLS_IN_CATALOG, ToolCheck, ToolHost, ToolSpec};
use crate::trace::{ActionOutcome, ActionTrace, HistoryEntry, PlanTrace, StepTimings, StepTrace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendError {
    StaleElement,
    Unsupported,
    Unavailable,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlannerError {
    Unavailable,
    Timeout,
    Refused,
    Rejected,
    Truncated,
}

pub trait Backend {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError>;
    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError>;
}

pub trait Planner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError>;

    fn escalate(&mut self, _reason: Escalation) -> bool {
        false
    }

    fn escalation_stats(&self) -> Option<EscalationStats> {
        None
    }
}

impl<P: Planner + ?Sized> Planner for Box<P> {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        (**self).plan(request)
    }

    fn escalate(&mut self, reason: Escalation) -> bool {
        (**self).escalate(reason)
    }

    fn escalation_stats(&self) -> Option<EscalationStats> {
        (**self).escalation_stats()
    }
}

impl<B: Backend + ?Sized> Backend for Box<B> {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        (**self).snapshot()
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        (**self).perform(target, command)
    }
}

pub struct ConfirmationRequest<'a> {
    pub application: &'a str,
    pub command: &'a Command,
    pub risk: Risk,
    pub target_role: Option<Role>,
    pub target_name: Option<&'a str>,
    pub detail: Option<&'a str>,
    pub track_record: TrackRecord,
}

pub trait Confirmer {
    fn confirm(&mut self, request: &ConfirmationRequest<'_>) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunLimits {
    pub max_steps: usize,
    pub max_actions: usize,
    pub max_consecutive_rejections: usize,
    pub history_len: usize,
    pub deadline: Duration,
    pub budget: ObservationBudget,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            max_steps: 25,
            max_actions: 60,
            max_consecutive_rejections: 2,
            history_len: 8,
            deadline: Duration::from_secs(300),
            budget: ObservationBudget::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    pub result: OperationResult,
    pub steps: Vec<StepTrace>,
}

pub struct Engine<B, P, C> {
    backend: B,
    planner: P,
    confirmer: C,
    policy: Policy,
    limits: RunLimits,
    cancelled: Arc<AtomicBool>,
    memory: Option<RecipeBook>,
    receipts: Option<ReceiptLog>,
    observe_changes: bool,
    selection: Option<SelectionBudget>,
    tools: Option<Box<dyn ToolHost>>,
    catalog: Vec<ToolSpec>,
}

struct Receipted<'a> {
    application: &'a str,
    action: &'a str,
    risk: Risk,
    target: Option<(Role, &'a str)>,
    confirmed: bool,
    outcome: ActionOutcome,
}

#[derive(PartialEq, Eq)]
enum End {
    Committed,
    Indeterminate,
    Refused(&'static str, &'static str),
    Failed(&'static str, &'static str, bool),
}

struct Run<'a> {
    task: &'a str,
    goal: Option<&'a Goal>,
    correlation_id: CorrelationId,
    evidence: Vec<VerificationEvidence>,
    steps: Vec<StepTrace>,
    history: VecDeque<HistoryEntry>,
    next_snapshot: u32,
    timings: StepTimings,
    actions_run: usize,
    last_effect_observed: bool,
    tokens: Option<TokenUsage>,
    application: String,
    replay: Option<Replay>,
    replay_used: bool,
    model_calls: usize,
    executed: Vec<RecipeStep>,
    source: StepSource,
    conversation: Vec<Exchange>,
    seen: Option<Snapshot>,
    history_pushed: usize,
    history_sent: usize,
    refs: StableRefs,
    reveal: bool,
}

pub const MAX_CONVERSATION_TURNS: usize = 8;

#[derive(Clone, Copy, Default)]
struct StepSource {
    request_bytes: usize,
    fresh_bytes: usize,
    from_memory: bool,
}

impl<B: Backend, P: Planner, C: Confirmer> Engine<B, P, C> {
    pub fn new(backend: B, planner: P, confirmer: C, policy: Policy, limits: RunLimits) -> Self {
        Self {
            backend,
            planner,
            confirmer,
            policy,
            limits,
            cancelled: Arc::new(AtomicBool::new(false)),
            memory: None,
            receipts: None,
            observe_changes: false,
            selection: None,
            tools: None,
            catalog: Vec::new(),
        }
    }

    pub fn with_tools(mut self, host: Box<dyn ToolHost>) -> Self {
        self.catalog = host.catalog();
        self.catalog.truncate(MAX_TOOLS_IN_CATALOG);
        self.policy
            .allow_tools(self.catalog.iter().map(|tool| tool.name.clone()));
        self.tools = Some(host);
        self
    }

    pub fn with_memory(mut self, memory: RecipeBook) -> Self {
        self.memory = Some(memory);
        self
    }

    pub fn memory(&self) -> Option<&RecipeBook> {
        self.memory.as_ref()
    }

    pub fn take_memory(&mut self) -> Option<RecipeBook> {
        self.memory.take()
    }

    pub fn with_element_selection(mut self, budget: SelectionBudget) -> Self {
        self.selection = Some(budget);
        self
    }

    pub fn with_change_observations(mut self) -> Self {
        self.observe_changes = true;
        self
    }

    pub fn with_receipts(mut self, receipts: ReceiptLog) -> Self {
        self.receipts = Some(receipts);
        self
    }

    pub fn receipts(&self) -> Option<&ReceiptLog> {
        self.receipts.as_ref()
    }

    pub fn take_receipts(&mut self) -> Option<ReceiptLog> {
        self.receipts.take()
    }

    fn record_receipt(
        &mut self,
        record: Receipted<'_>,
        before: &Snapshot,
        after: Option<&Snapshot>,
    ) {
        if self.receipts.is_none() {
            return;
        }
        let before = snapshot_digest(before);
        let after = after.map(snapshot_digest);
        if let Some(log) = self.receipts.as_mut() {
            log.append(&ActionRecord {
                application: record.application,
                action: record.action,
                risk: record.risk,
                target: record.target,
                confirmed: record.confirmed,
                outcome: record.outcome,
                before: &before,
                after: after.as_deref(),
            });
        }
    }

    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelled)
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn into_parts(self) -> (B, P, C) {
        (self.backend, self.planner, self.confirmer)
    }

    pub fn run(&mut self, task: &str) -> RunReport {
        self.start(task, None)
    }

    pub fn run_toward(&mut self, task: &str, goal: &Goal) -> RunReport {
        self.start(task, Some(goal))
    }

    fn start(&mut self, task: &str, goal: Option<&Goal>) -> RunReport {
        let mut run = Run {
            task,
            goal,
            correlation_id: CorrelationId::generate(),
            evidence: Vec::new(),
            steps: Vec::new(),
            history: VecDeque::with_capacity(self.limits.history_len + 1),
            next_snapshot: 1,
            timings: StepTimings::default(),
            actions_run: 0,
            last_effect_observed: false,
            tokens: None,
            application: String::new(),
            replay: None,
            replay_used: false,
            model_calls: 0,
            executed: Vec::new(),
            source: StepSource::default(),
            conversation: Vec::new(),
            seen: None,
            history_pushed: 0,
            history_sent: 0,
            refs: StableRefs::default(),
            reveal: false,
        };
        let end = self.drive(&mut run);
        if end == End::Committed
            && let Some(memory) = self.memory.as_mut()
        {
            if run.replay_used && run.model_calls == 0 {
                memory.reinforce(task, &run.application);
            } else if !run.executed.is_empty() {
                memory.record(task, &run.application, std::mem::take(&mut run.executed));
            }
        }
        RunReport {
            result: finish(end, run.correlation_id, run.evidence),
            steps: run.steps,
        }
    }

    fn drive(&mut self, run: &mut Run<'_>) -> End {
        let started = Instant::now();
        let clock = Instant::now();
        let mut snapshot = match self.observe(run) {
            Ok(snapshot) => snapshot,
            Err(end) => return end,
        };
        run.timings.observe = clock.elapsed();
        run.application = snapshot.application().to_owned();
        if run
            .goal
            .is_some_and(|goal| goal.check(&snapshot) == GoalCheck::Met)
        {
            push_evidence(
                run,
                VerificationEvidenceKind::DiagnosticArtifact,
                "goal_already_met",
                "The declared end state held before any action, so it cannot prove an effect.",
            );
            return End::Indeterminate;
        }
        run.replay = self
            .memory
            .as_ref()
            .and_then(|memory| memory.find(run.task, snapshot.application()))
            .map(|recipe| Replay::new(&recipe));
        let mut consecutive_rejections = 0;
        for step in 1..=self.limits.max_steps {
            if self.cancelled.load(Ordering::SeqCst) {
                return End::Refused("cancelled", "The run was cancelled before completion.");
            }
            if started.elapsed() > self.limits.deadline {
                return End::Indeterminate;
            }
            let remembered = run
                .replay
                .as_mut()
                .and_then(|replay| replay.next_reply(&snapshot));
            if remembered.is_none() {
                run.replay = None;
            }
            let from_memory = remembered.is_some();
            run.replay_used |= from_memory;
            let (reply, request_bytes, fresh_bytes) = match remembered {
                Some(reply) => {
                    run.seen = None;
                    run.conversation.clear();
                    (reply, 0, 0)
                }
                None => {
                    let request = self.request_for(run, &snapshot);
                    let clock = Instant::now();
                    let reply = self.planner.plan(&request);
                    run.timings.plan = clock.elapsed();
                    run.model_calls += 1;
                    match reply {
                        Ok(reply) => {
                            run.tokens = reply.usage;
                            let sizes = (request.byte_len(), request.fresh_len());
                            if self.observe_changes {
                                run.conversation = request.earlier;
                                run.conversation.push(Exchange {
                                    request: request.text,
                                    reply: reply.text.clone(),
                                });
                                run.seen = Some(snapshot.clone());
                                run.history_sent = run.history_pushed;
                            }
                            (reply.text, sizes.0, sizes.1)
                        }
                        Err(error) => {
                            return End::Failed(
                                "planner_error",
                                "The planner did not return a reply.",
                                matches!(error, PlannerError::Timeout | PlannerError::Unavailable),
                            );
                        }
                    }
                }
            };
            run.source = StepSource {
                request_bytes,
                fresh_bytes,
                from_memory,
            };
            if self.cancelled.load(Ordering::SeqCst) {
                return End::Refused("cancelled", "The run was cancelled before completion.");
            }
            let plan = match parse_plan(&reply, &snapshot, &self.policy) {
                Ok(plan) => {
                    consecutive_rejections = 0;
                    plan
                }
                Err(rejection) if from_memory => {
                    run.replay = None;
                    self.record_step(
                        run,
                        step,
                        PlanTrace::Rejected(rejection),
                        Vec::new(),
                        &snapshot,
                    );
                    continue;
                }
                Err(rejection) => {
                    self.planner.escalate(Escalation::Rejected);
                    consecutive_rejections += 1;
                    self.record_step(
                        run,
                        step,
                        PlanTrace::Rejected(rejection),
                        Vec::new(),
                        &snapshot,
                    );
                    self.remember(run, HistoryEntry::Rejected { step, rejection });
                    if consecutive_rejections >= self.limits.max_consecutive_rejections {
                        return End::Refused(
                            "plan_rejected",
                            "The planner repeatedly proposed actions that failed validation.",
                        );
                    }
                    continue;
                }
            };
            match plan.status {
                PlanStatus::Done => {
                    self.record_step(
                        run,
                        step,
                        PlanTrace::Accepted(PlanStatus::Done),
                        Vec::new(),
                        &snapshot,
                    );
                    if run.goal.is_some()
                        && !from_memory
                        && self.planner.escalate(Escalation::ClaimedDoneEarly)
                    {
                        continue;
                    }
                    if run.goal.is_some() {
                        push_evidence(
                            run,
                            VerificationEvidenceKind::DiagnosticArtifact,
                            "goal_not_observed",
                            "The planner reported done, but the declared end state was not observed.",
                        );
                        return End::Indeterminate;
                    }
                    return if run.last_effect_observed {
                        End::Committed
                    } else {
                        End::Indeterminate
                    };
                }
                PlanStatus::GiveUp => {
                    self.record_step(
                        run,
                        step,
                        PlanTrace::Accepted(PlanStatus::GiveUp),
                        Vec::new(),
                        &snapshot,
                    );
                    if !from_memory && self.planner.escalate(Escalation::GaveUp) {
                        continue;
                    }
                    return End::Refused(
                        "planner_gave_up",
                        "The planner reported that it cannot complete the task.",
                    );
                }
                PlanStatus::Continue => {}
            }
            let planned_id = snapshot.id();
            let recorded: Vec<Option<RecipeStep>> =
                plan.actions
                    .iter()
                    .map(|action| {
                        Some(RecipeStep {
                            action: memory::stored(&action.command)?,
                            target: action.target.as_ref().and_then(|(reference, _)| {
                                memory::signature(&snapshot, *reference)
                            }),
                        })
                    })
                    .collect();
            let (next, traces, end) =
                self.execute_batch(run, step, planned_id, plan.actions, snapshot);
            for (trace, recipe_step) in traces.iter().zip(recorded) {
                if matches!(
                    trace.outcome,
                    ActionOutcome::Verified | ActionOutcome::Unverified
                ) && let Some(recipe_step) = recipe_step
                {
                    run.executed.push(recipe_step);
                }
            }
            if from_memory
                && traces
                    .iter()
                    .any(|trace| trace.outcome == ActionOutcome::Stale)
            {
                run.replay = None;
            }
            if !from_memory
                && !traces.is_empty()
                && traces.iter().all(|trace| {
                    matches!(
                        trace.outcome,
                        ActionOutcome::Stale | ActionOutcome::Failed | ActionOutcome::Unverified
                    )
                })
                && traces.iter().any(|trace| trace.kind != "show")
            {
                self.planner.escalate(Escalation::NoEffect);
            }
            self.record_step(
                run,
                step,
                PlanTrace::Accepted(PlanStatus::Continue),
                traces,
                &next,
            );
            if let Some(end) = end {
                return end;
            }
            if run.actions_run > 0
                && run
                    .goal
                    .is_some_and(|goal| goal.check(&next) == GoalCheck::Met)
            {
                push_evidence(
                    run,
                    VerificationEvidenceKind::ExternalSideEffectObservation,
                    "goal_observed",
                    "The task's declared end state was observed after the actions.",
                );
                return End::Committed;
            }
            snapshot = next;
        }
        End::Indeterminate
    }

    fn execute_batch(
        &mut self,
        run: &mut Run<'_>,
        step: usize,
        planned_id: SnapshotId,
        actions: Vec<ValidatedAction>,
        mut current: Snapshot,
    ) -> (Snapshot, Vec<ActionTrace>, Option<End>) {
        let mut traces = Vec::with_capacity(actions.len());
        for action in actions {
            let kind = action.command.kind();
            let planned_target = action
                .target
                .as_ref()
                .map(|(reference, _)| (planned_id, *reference));
            if run.actions_run >= self.limits.max_actions {
                return (current, traces, Some(End::Indeterminate));
            }
            if action.command == Command::Show {
                run.reveal = true;
                traces.push(ActionTrace {
                    kind,
                    risk: Risk::None,
                    outcome: ActionOutcome::Unverified,
                });
                self.remember(
                    run,
                    HistoryEntry::Action {
                        step,
                        kind,
                        target: planned_target,
                        outcome: ActionOutcome::Unverified,
                    },
                );
                continue;
            }
            if let Command::Tool { name, args } = &action.command {
                let (outcome, risk, end) = self.run_tool(run, step, &current, name, args);
                traces.push(ActionTrace {
                    kind,
                    risk,
                    outcome,
                });
                if end.is_some() {
                    return (current, traces, end);
                }
                continue;
            }
            let target_element = match &action.target {
                Some((_, handle)) => match current.find_by_handle(handle) {
                    Some(element) if element.raw.states.enabled => Some(element.raw.clone()),
                    _ => {
                        traces.push(ActionTrace {
                            kind,
                            risk: action.risk,
                            outcome: ActionOutcome::Stale,
                        });
                        self.remember(
                            run,
                            HistoryEntry::Action {
                                step,
                                kind,
                                target: planned_target,
                                outcome: ActionOutcome::Stale,
                            },
                        );
                        break;
                    }
                },
                None => None,
            };
            let risk = action
                .risk
                .max(derive_risk(&action.command, target_element.as_ref()));
            let receipt_target = target_element
                .as_ref()
                .map(|element| (element.role, element.name.as_str()));
            let confirmed = risk.requires_confirmation();
            if confirmed {
                let track_record = self
                    .receipts
                    .as_ref()
                    .map_or_else(TrackRecord::default, |log| {
                        log.track_record(current.application(), kind, receipt_target)
                    });
                let request = ConfirmationRequest {
                    application: current.application(),
                    command: &action.command,
                    risk,
                    target_role: target_element.as_ref().map(|element| element.role),
                    target_name: target_element.as_ref().map(|element| element.name.as_str()),
                    detail: None,
                    track_record,
                };
                if !self.confirmer.confirm(&request) {
                    self.record_receipt(
                        Receipted {
                            application: current.application(),
                            action: kind,
                            risk,
                            target: receipt_target,
                            confirmed: false,
                            outcome: ActionOutcome::Declined,
                        },
                        &current,
                        None,
                    );
                    traces.push(ActionTrace {
                        kind,
                        risk,
                        outcome: ActionOutcome::Declined,
                    });
                    self.remember(
                        run,
                        HistoryEntry::Action {
                            step,
                            kind,
                            target: planned_target,
                            outcome: ActionOutcome::Declined,
                        },
                    );
                    return (
                        current,
                        traces,
                        Some(End::Refused(
                            "confirmation_declined",
                            "The user declined a required confirmation.",
                        )),
                    );
                }
            }
            if self.cancelled.load(Ordering::SeqCst) {
                return (
                    current,
                    traces,
                    Some(End::Refused(
                        "cancelled",
                        "The run was cancelled before completion.",
                    )),
                );
            }
            let handle = action.target.as_ref().map(|(_, handle)| handle);
            let clock = Instant::now();
            let performed = self.backend.perform(handle, &action.command);
            run.timings.act += clock.elapsed();
            match performed {
                Ok(()) => {}
                Err(BackendError::StaleElement) => {
                    self.record_receipt(
                        Receipted {
                            application: current.application(),
                            action: kind,
                            risk,
                            target: receipt_target,
                            confirmed,
                            outcome: ActionOutcome::Stale,
                        },
                        &current,
                        None,
                    );
                    traces.push(ActionTrace {
                        kind,
                        risk,
                        outcome: ActionOutcome::Stale,
                    });
                    self.remember(
                        run,
                        HistoryEntry::Action {
                            step,
                            kind,
                            target: planned_target,
                            outcome: ActionOutcome::Stale,
                        },
                    );
                    break;
                }
                Err(_) => {
                    self.record_receipt(
                        Receipted {
                            application: current.application(),
                            action: kind,
                            risk,
                            target: receipt_target,
                            confirmed,
                            outcome: ActionOutcome::Failed,
                        },
                        &current,
                        None,
                    );
                    traces.push(ActionTrace {
                        kind,
                        risk,
                        outcome: ActionOutcome::Failed,
                    });
                    return (
                        current,
                        traces,
                        Some(End::Failed(
                            "backend_error",
                            "The platform backend could not perform an action.",
                            false,
                        )),
                    );
                }
            }
            run.actions_run += 1;
            push_evidence(
                run,
                VerificationEvidenceKind::OsApiReturn,
                "action_returned",
                "The platform backend reported that the action was performed.",
            );
            let clock = Instant::now();
            let after = match self.observe(run) {
                Ok(after) => after,
                Err(end) => {
                    self.record_receipt(
                        Receipted {
                            application: current.application(),
                            action: kind,
                            risk,
                            target: receipt_target,
                            confirmed,
                            outcome: ActionOutcome::Unverified,
                        },
                        &current,
                        None,
                    );
                    traces.push(ActionTrace {
                        kind,
                        risk,
                        outcome: ActionOutcome::Unverified,
                    });
                    return (current, traces, Some(end));
                }
            };
            let effect = observed_effect(
                &action.command,
                target_element.as_ref(),
                handle,
                &current,
                &after,
            );
            run.timings.verify += clock.elapsed();
            let outcome = match effect {
                Some((code, description)) => {
                    push_evidence(
                        run,
                        VerificationEvidenceKind::ExternalSideEffectObservation,
                        code,
                        description,
                    );
                    ActionOutcome::Verified
                }
                None => ActionOutcome::Unverified,
            };
            run.last_effect_observed = outcome == ActionOutcome::Verified;
            self.record_receipt(
                Receipted {
                    application: current.application(),
                    action: kind,
                    risk,
                    target: receipt_target,
                    confirmed,
                    outcome,
                },
                &current,
                Some(&after),
            );
            traces.push(ActionTrace {
                kind,
                risk,
                outcome,
            });
            self.remember(
                run,
                HistoryEntry::Action {
                    step,
                    kind,
                    target: planned_target,
                    outcome,
                },
            );
            current = after;
        }
        (current, traces, None)
    }

    fn run_tool(
        &mut self,
        run: &mut Run<'_>,
        step: usize,
        current: &Snapshot,
        name: &str,
        args: &str,
    ) -> (ActionOutcome, Risk, Option<End>) {
        let command = Command::Tool {
            name: name.to_owned(),
            args: args.to_owned(),
        };
        let Some(host) = self.tools.as_mut() else {
            return (ActionOutcome::Failed, Risk::None, None);
        };
        let (risk, confirmed, result) = match host.check(name, args) {
            ToolCheck::Refused(reason) => (Risk::None, false, Err(format!("refused: {reason}"))),
            ToolCheck::Allowed => (Risk::None, false, Ok(())),
            ToolCheck::NeedsConfirmation { risk, reason } => {
                let risk = risk.max(Risk::External);
                let track_record =
                    self.receipts
                        .as_ref()
                        .map_or_else(TrackRecord::default, |log| {
                            log.track_record(
                                current.application(),
                                "tool",
                                Some((Role::Other, name)),
                            )
                        });
                let request = ConfirmationRequest {
                    application: current.application(),
                    command: &command,
                    risk,
                    target_role: None,
                    target_name: Some(name),
                    detail: Some(&reason),
                    track_record,
                };
                if !self.confirmer.confirm(&request) {
                    self.record_receipt(
                        Receipted {
                            application: current.application(),
                            action: "tool",
                            risk,
                            target: Some((Role::Other, name)),
                            confirmed: false,
                            outcome: ActionOutcome::Declined,
                        },
                        current,
                        None,
                    );
                    self.remember(
                        run,
                        HistoryEntry::Tool {
                            step,
                            name: name.to_owned(),
                            result: "declined by user".to_owned(),
                        },
                    );
                    return (
                        ActionOutcome::Declined,
                        risk,
                        Some(End::Refused(
                            "confirmation_declined",
                            "The user declined a required confirmation.",
                        )),
                    );
                }
                (risk, true, Ok(()))
            }
        };
        if self.cancelled.load(Ordering::SeqCst) {
            return (
                ActionOutcome::Declined,
                risk,
                Some(End::Refused(
                    "cancelled",
                    "The run was cancelled before completion.",
                )),
            );
        }
        let clock = Instant::now();
        let called = result.and_then(|()| {
            self.tools.as_mut().map_or_else(
                || Err("no tools".to_owned()),
                |host| host.call(name, args, confirmed),
            )
        });
        run.timings.act += clock.elapsed();
        run.actions_run += 1;
        let (outcome, text) = match called {
            Ok(text) => (ActionOutcome::Unverified, text),
            Err(reason) => (ActionOutcome::Failed, reason),
        };
        self.record_receipt(
            Receipted {
                application: current.application(),
                action: "tool",
                risk,
                target: Some((Role::Other, name)),
                confirmed,
                outcome,
            },
            current,
            None,
        );
        self.remember(
            run,
            HistoryEntry::Tool {
                step,
                name: name.to_owned(),
                result: text.chars().take(MAX_TOOL_RESULT_CHARS).collect(),
            },
        );
        (outcome, risk, None)
    }

    fn observe(&mut self, run: &mut Run<'_>) -> Result<Snapshot, End> {
        let raw = self.backend.snapshot().map_err(|_| {
            End::Failed(
                "backend_error",
                "The platform backend could not observe the application.",
                true,
            )
        })?;
        let stable = self.observe_changes.then_some(&mut run.refs);
        let snapshot = Snapshot::build_with(
            SnapshotId(run.next_snapshot),
            raw,
            self.limits.budget,
            stable,
        );
        run.next_snapshot += 1;
        if self.policy.allows_application(snapshot.application()) {
            Ok(snapshot)
        } else {
            Err(End::Refused(
                "application_not_allowed",
                "The observed application is not on the allowlist.",
            ))
        }
    }

    fn request_for(&self, run: &mut Run<'_>, snapshot: &Snapshot) -> PlannerRequest {
        if let Some(seen) = run.seen.as_ref()
            && self.observe_changes
            && run.conversation.len() < MAX_CONVERSATION_TURNS
        {
            let history = run.history.make_contiguous();
            let new = (run.history_pushed - run.history_sent).min(history.len());
            let system = if self.catalog.is_empty() {
                PLANNER_CONTRACT
            } else {
                PLANNER_CONTRACT_WITH_TOOLS
            };
            return build_followup(
                system,
                std::mem::take(&mut run.conversation),
                &history[history.len() - new..],
                snapshot,
                seen,
            );
        }
        run.conversation.clear();
        let reveal = std::mem::take(&mut run.reveal);
        let keep = self.selection.filter(|_| !reveal).and_then(|budget| {
            let recent: Vec<ElementRef> = run
                .history
                .iter()
                .filter_map(|entry| match entry {
                    HistoryEntry::Action {
                        target: Some((_, reference)),
                        ..
                    } => Some(*reference),
                    _ => None,
                })
                .collect();
            select_elements(snapshot, run.task, &recent, budget)
        });
        build_request_selected(
            run.task,
            run.history.make_contiguous(),
            snapshot,
            &self.catalog,
            keep.as_deref(),
        )
    }

    fn remember(&self, run: &mut Run<'_>, entry: HistoryEntry) {
        run.history_pushed += 1;
        run.history.push_back(entry);
        while run.history.len() > self.limits.history_len {
            run.history.pop_front();
        }
    }

    fn record_step(
        &self,
        run: &mut Run<'_>,
        index: usize,
        plan: PlanTrace,
        actions: Vec<ActionTrace>,
        snapshot: &Snapshot,
    ) {
        let source = std::mem::take(&mut run.source);
        run.steps.push(StepTrace {
            index,
            plan,
            actions,
            timings: std::mem::take(&mut run.timings),
            request_bytes: source.request_bytes,
            fresh_bytes: source.fresh_bytes,
            observed_elements: snapshot.elements().len(),
            tokens: run.tokens.take(),
            from_memory: source.from_memory,
        });
    }
}

fn observed_effect(
    command: &Command,
    before: Option<&RawElement>,
    handle: Option<&ElementHandle>,
    previous: &Snapshot,
    after: &Snapshot,
) -> Option<(&'static str, &'static str)> {
    let now = handle
        .and_then(|handle| after.find_by_handle(handle))
        .map(|element| &element.raw);
    let state = ("state_observed", "The target's state changed as requested.");
    match command {
        Command::SetValue(text) => (now?.value.as_deref() == Some(text.as_str())).then_some((
            "value_observed",
            "The target's value equals the requested text.",
        )),
        Command::Toggle => {
            let (was, is) = (before?.states.checked?, now?.states.checked?);
            (was != is).then_some(state)
        }
        Command::Expand => (now?.states.expanded == Some(true)).then_some(state),
        Command::Collapse => (now?.states.expanded == Some(false)).then_some(state),
        Command::Select => (now?.states.selected == Some(true)).then_some(state),
        Command::Invoke
        | Command::Focus
        | Command::ScrollIntoView
        | Command::Scroll(_)
        | Command::Key(_)
        | Command::Navigate(_) => (previous.fingerprint() != after.fingerprint()).then_some((
            "ui_changed",
            "The application's observed state changed after the action.",
        )),
        Command::Tool { .. } | Command::Show => None,
    }
}

fn push_evidence(run: &mut Run<'_>, kind: VerificationEvidenceKind, code: &str, description: &str) {
    if let Ok(evidence) =
        VerificationEvidence::new(kind, code, description, UtcInstant::now(), None)
    {
        run.evidence.push(evidence);
    }
}

fn finish(
    end: End,
    correlation_id: CorrelationId,
    evidence: Vec<VerificationEvidence>,
) -> OperationResult {
    match end {
        End::Committed => OperationResult::committed(correlation_id, evidence.clone())
            .unwrap_or_else(|_| OperationResult::indeterminate(correlation_id, evidence)),
        End::Indeterminate => OperationResult::indeterminate(correlation_id, evidence),
        End::Refused(code, message) => match RefusalInfo::new(code, message) {
            Ok(refusal) => OperationResult::refused(correlation_id, refusal, evidence),
            Err(_) => OperationResult::indeterminate(correlation_id, evidence),
        },
        End::Failed(code, message, transient) => match FailureInfo::new(code, message, transient) {
            Ok(failure) => OperationResult::failed(correlation_id, failure, evidence),
            Err(_) => OperationResult::indeterminate(correlation_id, evidence),
        },
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::StaleElement => "the target element no longer exists",
            Self::Unsupported => "the target does not support the action",
            Self::Unavailable => "the application is unavailable",
            Self::Failed => "the platform call failed",
        })
    }
}

impl std::error::Error for BackendError {}

impl fmt::Display for PlannerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the planner is unavailable",
            Self::Timeout => "the planner timed out",
            Self::Refused => "the model declined the request",
            Self::Rejected => "the model provider rejected the request",
            Self::Truncated => "the model reply was cut off by the token limit",
        })
    }
}

impl std::error::Error for PlannerError {}
