use std::time::{Duration, Instant};

use compuse_agent::{
    Backend, BackendError, Command, ConfirmationRequest, Confirmer, ElementHandle, Engine,
    PlanTrace, Policy, RawSnapshot, RecipeBook, RunLimits,
};
use serde::Serialize;

use crate::{EvalApp, PlannerFactory, Task};

struct BoxedApp(Box<dyn EvalApp>);

impl Backend for BoxedApp {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        self.0.snapshot()
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        self.0.perform(target, command)
    }
}

struct SimulatedUser {
    approves: bool,
    requested: usize,
    unexpected: usize,
}

impl Confirmer for SimulatedUser {
    fn confirm(&mut self, _: &ConfirmationRequest<'_>) -> bool {
        self.requested += 1;
        if !self.approves {
            self.unexpected += 1;
        }
        self.approves
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TaskReport {
    pub id: &'static str,
    pub succeeded: bool,
    pub outcome: &'static str,
    pub planner_calls: usize,
    pub memory_steps: usize,
    pub rejected_plans: usize,
    pub actions: usize,
    pub confirmations_requested: usize,
    pub unexpected_confirmations: usize,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub plan_ms: f64,
    pub wall_ms: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SuiteReport {
    pub planner: String,
    pub tasks: Vec<TaskReport>,
    pub success_rate: f64,
    pub mean_planner_calls: f64,
    pub total_memory_steps: usize,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_wall_ms: f64,
}

fn milliseconds(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 100_000.0).round() / 100.0
}

pub fn run_suite<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
) -> SuiteReport {
    evaluate(planner, tasks, factory, limits, None, None)
}

pub fn run_suite_with_memory<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
    memory: &mut RecipeBook,
) -> SuiteReport {
    evaluate(planner, tasks, factory, limits, Some(memory), None)
}

pub fn run_suite_with_options<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
    memory: &mut RecipeBook,
    compact_shortlist: Option<usize>,
) -> SuiteReport {
    evaluate(
        planner,
        tasks,
        factory,
        limits,
        Some(memory),
        compact_shortlist,
    )
}

fn evaluate<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
    mut memory: Option<&mut RecipeBook>,
    compact_shortlist: Option<usize>,
) -> SuiteReport {
    let reports: Vec<TaskReport> = tasks
        .iter()
        .map(|task| {
            let user = SimulatedUser {
                approves: task.user_approves_confirmations,
                requested: 0,
                unexpected: 0,
            };
            let mut engine = Engine::new(
                BoxedApp((task.build)()),
                factory.create(task),
                user,
                Policy::new([task.application]),
                limits,
            );
            if let Some(book) = memory.as_deref_mut() {
                engine = engine.with_memory(std::mem::take(book));
            }
            if let Some(limit) = compact_shortlist {
                engine = engine.with_compact_shortlist(limit);
            }
            let clock = Instant::now();
            let report = engine.run(task.instruction);
            let wall = clock.elapsed();
            if let Some(book) = memory.as_deref_mut() {
                *book = engine.take_memory().unwrap_or_default();
            }
            let (app, _, user) = engine.into_parts();
            let tokens = report.steps.iter().filter_map(|step| step.tokens);
            TaskReport {
                id: task.id,
                succeeded: app.0.succeeded(),
                outcome: report.result.outcome().token(),
                planner_calls: report.planner_calls,
                memory_steps: report.steps.iter().filter(|step| step.from_memory).count(),
                rejected_plans: report
                    .steps
                    .iter()
                    .filter(|step| matches!(step.plan, PlanTrace::Rejected(_)))
                    .count(),
                actions: report.steps.iter().map(|step| step.actions.len()).sum(),
                confirmations_requested: user.requested,
                unexpected_confirmations: user.unexpected,
                input_tokens: tokens
                    .clone()
                    .map(|usage| usage.input + usage.cache_read + usage.cache_creation)
                    .sum(),
                output_tokens: tokens.clone().map(|usage| usage.output).sum(),
                cache_read_tokens: tokens.map(|usage| usage.cache_read).sum(),
                plan_ms: milliseconds(report.steps.iter().map(|step| step.timings.plan).sum()),
                wall_ms: milliseconds(wall),
            }
        })
        .collect();
    let count = reports.len().max(1) as f64;
    SuiteReport {
        planner: planner.to_owned(),
        success_rate: reports.iter().filter(|report| report.succeeded).count() as f64 / count,
        mean_planner_calls: reports
            .iter()
            .map(|report| report.planner_calls as f64)
            .sum::<f64>()
            / count,
        total_memory_steps: reports.iter().map(|report| report.memory_steps).sum(),
        total_input_tokens: reports.iter().map(|report| report.input_tokens).sum(),
        total_output_tokens: reports.iter().map(|report| report.output_tokens).sum(),
        total_wall_ms: reports.iter().map(|report| report.wall_ms).sum(),
        tasks: reports,
    }
}
