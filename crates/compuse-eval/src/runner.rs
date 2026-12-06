use std::time::{Duration, Instant};

use compuse_agent::{
    Backend, BackendError, Command, ConfirmationRequest, Confirmer, ElementHandle, Engine,
    PlanTrace, Policy, RawSnapshot, RecipeBook, RunLimits,
};
use serde::Serialize;

use crate::{EvalApp, PlannerFactory, Task};

struct BoxedApp(Box<dyn EvalApp>, usize);

const DISTRACTOR: u8 = 0xFF;

const MENUS: [&str; 8] = [
    "File", "Edit", "View", "Insert", "Format", "Tools", "Window", "Help",
];

const TOOLS: [&str; 24] = [
    "Undo",
    "Redo",
    "Cut",
    "Copy",
    "Paste",
    "Print",
    "Zoom in",
    "Zoom out",
    "Bold",
    "Italic",
    "Underline",
    "Align left",
    "Align right",
    "Bullets",
    "Numbering",
    "Insert link",
    "Insert image",
    "Share",
    "Comments",
    "History",
    "Find",
    "Spelling",
    "Full screen",
    "Sync",
];

const SIDEBAR: [&str; 12] = [
    "Inbox",
    "Drafts",
    "Archive",
    "Search history",
    "Recent",
    "Starred",
    "Shared with me",
    "Notes archive",
    "Settings sync",
    "Trash",
    "Tags",
    "Project Alpha",
];

fn distractors(count: usize) -> Vec<compuse_agent::RawElement> {
    use compuse_agent::{Capabilities, Capability, ElementStates, RawElement, Role};
    (0..count)
        .map(|index| {
            let (role, name, depth, capabilities): (Role, String, u16, &[Capability]) =
                match index % 4 {
                    0 => (
                        Role::MenuItem,
                        MENUS[index / 4 % MENUS.len()].to_owned(),
                        1,
                        &[Capability::Invoke, Capability::ExpandCollapse],
                    ),
                    1 => (
                        Role::Button,
                        TOOLS[index / 4 % TOOLS.len()].to_owned(),
                        2,
                        &[Capability::Invoke],
                    ),
                    2 => (
                        Role::ListItem,
                        format!("{} {}", SIDEBAR[index / 4 % SIDEBAR.len()], index / 48 + 1),
                        2,
                        &[Capability::Select, Capability::ScrollIntoView],
                    ),
                    _ => (
                        Role::Text,
                        format!(
                            "Status: {} items, last synced {} min ago",
                            index * 3 % 97,
                            index % 59
                        ),
                        1,
                        &[],
                    ),
                };
            let mut handle = vec![DISTRACTOR];
            handle.extend_from_slice(&u32::try_from(index).unwrap_or(u32::MAX).to_le_bytes());
            RawElement {
                handle: ElementHandle::new(handle),
                depth,
                role,
                name,
                value: None,
                is_password: false,
                states: ElementStates {
                    enabled: true,
                    ..ElementStates::default()
                },
                capabilities: Capabilities::of(capabilities),
                bounds: Default::default(),
                automation_id: None,
            }
        })
        .collect()
}

pub fn add_distractors(snapshot: &mut RawSnapshot, count: usize) {
    if count > 0 {
        let at = snapshot.elements.len().min(1);
        snapshot.elements.splice(at..at, distractors(count));
    }
}

impl Backend for BoxedApp {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        let mut snapshot = self.0.snapshot()?;
        add_distractors(&mut snapshot, self.1);
        Ok(snapshot)
    }

    fn perform(
        &mut self,
        target: Option<&ElementHandle>,
        command: &Command,
    ) -> Result<(), BackendError> {
        if target.is_some_and(|handle| handle.as_bytes().first() == Some(&DISTRACTOR)) {
            return Ok(());
        }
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
    pub request_bytes: usize,
    pub more_requests: usize,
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
    pub total_request_bytes: usize,
    pub mean_request_bytes_per_call: f64,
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
    evaluate(planner, tasks, factory, limits, None, 0)
}

pub fn run_suite_dense<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
    distractors: usize,
) -> SuiteReport {
    evaluate(planner, tasks, factory, limits, None, distractors)
}

pub fn run_suite_with_memory<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
    memory: &mut RecipeBook,
) -> SuiteReport {
    evaluate(planner, tasks, factory, limits, Some(memory), 0)
}

fn evaluate<F: PlannerFactory>(
    planner: &str,
    tasks: &[Task],
    factory: &mut F,
    limits: RunLimits,
    mut memory: Option<&mut RecipeBook>,
    distractors: usize,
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
                BoxedApp((task.build)(), distractors),
                factory.create(task),
                user,
                Policy::new([task.application]),
                limits,
            );
            if let Some(book) = memory.as_deref_mut() {
                engine = engine.with_memory(std::mem::take(book));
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
                planner_calls: report.steps.iter().filter(|step| !step.from_memory).count(),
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
                request_bytes: report.steps.iter().map(|step| step.request_bytes).sum(),
                more_requests: report
                    .steps
                    .iter()
                    .filter(|step| {
                        step.plan == PlanTrace::Accepted(compuse_agent::PlanStatus::More)
                    })
                    .count(),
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
        total_request_bytes: reports.iter().map(|report| report.request_bytes).sum(),
        mean_request_bytes_per_call: reports
            .iter()
            .map(|report| report.request_bytes)
            .sum::<usize>() as f64
            / reports
                .iter()
                .map(|report| report.planner_calls)
                .sum::<usize>()
                .max(1) as f64,
        tasks: reports,
    }
}
