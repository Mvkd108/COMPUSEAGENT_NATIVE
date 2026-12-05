use std::hint::black_box;
use std::time::{Duration, Instant};

use compuse_agent::{
    Backend, BackendError, Capabilities, Capability, Command, ConfirmationRequest, Confirmer,
    ElementHandle, ElementStates, Engine, ObservationBudget, Planner, PlannerError, PlannerReply,
    PlannerRequest, Policy, RawElement, RawSnapshot, ReceiptLog, Role, RunLimits, Snapshot,
    SnapshotId, build_request, parse_plan,
};
use serde_json::json;

const WINDOW_ELEMENTS: usize = 300;
const WARMUP: usize = 200;
const ITERATIONS: usize = 2000;
const ROUNDS: usize = 5;
const APPLICATION: &str = "bench.exe";

struct SyntheticApp {
    elements: usize,
    clicks: u32,
}

impl SyntheticApp {
    fn raw(&self) -> RawSnapshot {
        let roles = [
            (Role::Button, &[Capability::Invoke][..]),
            (Role::Edit, &[Capability::SetValue, Capability::Focus][..]),
            (Role::CheckBox, &[Capability::Toggle][..]),
            (
                Role::ListItem,
                &[Capability::Select, Capability::ScrollIntoView][..],
            ),
            (Role::Text, &[][..]),
            (Role::Text, &[][..]),
            (Role::Pane, &[][..]),
        ];
        let elements = (0..self.elements)
            .map(|index| {
                let (role, capabilities) = roles[index % roles.len()];
                let mut states = ElementStates::default();
                if role == Role::CheckBox {
                    states.checked = Some(index % 2 == 0);
                }
                let name = match role {
                    Role::Pane => String::new(),
                    Role::Text if index == 4 => format!("Clicked {} times", self.clicks),
                    _ => format!("{} item number {index}", role.as_str()),
                };
                RawElement {
                    handle: ElementHandle::new((index as u64).to_le_bytes().to_vec()),
                    depth: u16::try_from(1 + index % 4).unwrap_or(1),
                    role,
                    name,
                    value: (role == Role::Edit).then(|| format!("value {index}")),
                    is_password: false,
                    states,
                    capabilities: Capabilities::of(capabilities),
                    bounds: Default::default(),
                    automation_id: None,
                }
            })
            .collect();
        RawSnapshot {
            application: APPLICATION.to_owned(),
            elements,
        }
    }
}

impl Backend for SyntheticApp {
    fn snapshot(&mut self) -> Result<RawSnapshot, BackendError> {
        Ok(self.raw())
    }

    fn perform(&mut self, _: Option<&ElementHandle>, _: &Command) -> Result<(), BackendError> {
        self.clicks += 1;
        Ok(())
    }
}

struct ReplayPlanner {
    step: usize,
}

impl Planner for ReplayPlanner {
    fn plan(&mut self, request: &PlannerRequest) -> Result<PlannerReply, PlannerError> {
        let snapshot = request
            .text
            .split("observation:\nsnapshot ")
            .nth(1)
            .and_then(|header| header.split(' ').next())
            .ok_or(PlannerError::Refused)?;
        self.step += 1;
        Ok(PlannerReply::text(if self.step == 1 {
            format!(
                r#"{{"snapshot":"{snapshot}","status":"continue","actions":[{{"do":"invoke","ref":"e1"}}]}}"#
            )
        } else {
            format!(r#"{{"snapshot":"{snapshot}","status":"done","actions":[]}}"#)
        }))
    }
}

struct Approve;

impl Confirmer for Approve {
    fn confirm(&mut self, _: &ConfirmationRequest<'_>) -> bool {
        true
    }
}

fn percentile(samples: &[Duration], fraction: f64) -> f64 {
    let index = ((samples.len() - 1) as f64 * fraction).round() as usize;
    samples[index].as_secs_f64() * 1_000_000.0
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

fn measure(mut operation: impl FnMut()) -> serde_json::Value {
    let mut p50s = Vec::with_capacity(ROUNDS);
    let mut p95s = Vec::with_capacity(ROUNDS);
    let mut p99s = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        for _ in 0..WARMUP {
            operation();
        }
        let mut samples: Vec<Duration> = (0..ITERATIONS)
            .map(|_| {
                let clock = Instant::now();
                operation();
                clock.elapsed()
            })
            .collect();
        samples.sort_unstable();
        p50s.push(percentile(&samples, 0.50));
        p95s.push(percentile(&samples, 0.95));
        p99s.push(percentile(&samples, 0.99));
    }
    let spread = p50s.iter().copied().fold(f64::MIN, f64::max)
        / p50s.iter().copied().fold(f64::MAX, f64::min);
    json!({
        "unit": "microseconds",
        "rounds": ROUNDS,
        "iterations_per_round": ITERATIONS,
        "p50": round(median(&mut p50s)),
        "p95": round(median(&mut p95s)),
        "p99": round(median(&mut p99s)),
        "p50_spread_between_rounds": round(spread),
    })
}

fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn main() {
    let write_path = std::env::args()
        .skip_while(|argument| argument != "--write")
        .nth(1);
    let app = SyntheticApp {
        elements: WINDOW_ELEMENTS,
        clicks: 0,
    };
    let raw = app.raw();
    let budget = ObservationBudget::default();
    let policy = Policy::new([APPLICATION]);
    let snapshot = Snapshot::build(SnapshotId(1), raw.clone(), budget);
    let request = build_request(
        "Open the first item and confirm it was clicked",
        &[],
        &snapshot,
    );
    let plan = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e1"},{"do":"set_value","ref":"e2","text":"hello"},{"do":"toggle","ref":"e3"}]}"#;
    assert!(parse_plan(plan, &snapshot, &policy).is_ok());

    let snapshot_build = measure(|| {
        black_box(Snapshot::build(
            SnapshotId(1),
            black_box(raw.clone()),
            budget,
        ));
    });
    let raw_clone = measure(|| {
        black_box(black_box(&raw).clone());
    });
    let request_build = measure(|| {
        black_box(build_request(
            "Open the first item and confirm it was clicked",
            &[],
            black_box(&snapshot),
        ));
    });
    let plan_parse = measure(|| {
        black_box(parse_plan(black_box(plan), &snapshot, &policy).ok());
    });
    let mut steps_per_run = 0;
    let engine_run = measure(|| {
        let mut engine = Engine::new(
            SyntheticApp {
                elements: WINDOW_ELEMENTS,
                clicks: 0,
            },
            ReplayPlanner { step: 0 },
            Approve,
            Policy::new([APPLICATION]),
            RunLimits::default(),
        );
        let report = engine.run("Open the first item and confirm it was clicked");
        steps_per_run = report.steps.len();
        black_box(report);
    });
    let engine_run_with_receipts = measure(|| {
        let mut engine = Engine::new(
            SyntheticApp {
                elements: WINDOW_ELEMENTS,
                clicks: 0,
            },
            ReplayPlanner { step: 0 },
            Approve,
            Policy::new([APPLICATION]),
            RunLimits::default(),
        )
        .with_receipts(ReceiptLog::default());
        black_box(engine.run("Open the first item and confirm it was clicked"));
        black_box(engine.take_receipts());
    });
    let changed_run = {
        let mut engine = Engine::new(
            SyntheticApp {
                elements: WINDOW_ELEMENTS,
                clicks: 0,
            },
            ReplayPlanner { step: 0 },
            Approve,
            Policy::new([APPLICATION]),
            RunLimits::default(),
        )
        .with_change_observations();
        engine.run("Open the first item and confirm it was clicked")
    };
    let full_run = {
        let mut engine = Engine::new(
            SyntheticApp {
                elements: WINDOW_ELEMENTS,
                clicks: 0,
            },
            ReplayPlanner { step: 0 },
            Approve,
            Policy::new([APPLICATION]),
            RunLimits::default(),
        );
        engine.run("Open the first item and confirm it was clicked")
    };
    let second = |report: &compuse_agent::RunReport| {
        report
            .steps
            .get(1)
            .map_or((0, 0), |step| (step.request_bytes, step.fresh_bytes))
    };
    let (full_second_total, full_second_fresh) = second(&full_run);
    let (changed_second_total, changed_second_fresh) = second(&changed_run);
    let engine_run_with_changes = measure(|| {
        let mut engine = Engine::new(
            SyntheticApp {
                elements: WINDOW_ELEMENTS,
                clicks: 0,
            },
            ReplayPlanner { step: 0 },
            Approve,
            Policy::new([APPLICATION]),
            RunLimits::default(),
        )
        .with_change_observations();
        black_box(engine.run("Open the first item and confirm it was clicked"));
    });
    let selection_budget = compuse_agent::SelectionBudget::default();
    let select_cost = measure(|| {
        black_box(compuse_agent::select_elements(
            black_box(&snapshot),
            "Open the first item and confirm it was clicked",
            &[],
            selection_budget,
        ));
    });
    let selected_bytes = compuse_agent::select_elements(
        &snapshot,
        "Open the first item and confirm it was clicked",
        &[],
        selection_budget,
    )
    .map_or(0, |keep| {
        compuse_agent::build_request_selected(
            "Open the first item and confirm it was clicked",
            &[],
            &snapshot,
            &[],
            Some(&keep),
        )
        .byte_len()
    });
    let receipted = snapshot.clone();
    let snapshot_digest_cost = measure(|| {
        black_box(compuse_agent::snapshot_digest(black_box(&receipted)));
    });

    let report = json!({
        "schema": 1,
        "harness": "crates/compuse-bench",
        "machine": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "logical_cpus": std::thread::available_parallelism().map(|count| count.get()).unwrap_or(0),
            "note": "Each metric is the median over rounds; compare only against runs on the same machine, and treat differences within p50_spread_between_rounds as noise.",
        },
        "workload": {
            "window_elements": WINDOW_ELEMENTS,
            "observed_elements": snapshot.elements().len(),
            "dropped_elements": snapshot.dropped(),
            "synthetic": true,
            "excludes": "real accessibility API calls, input injection, and model latency, which need a real desktop and provider",
        },
        "metrics": {
            "model_bytes_per_step": request.byte_len(),
            "observation_bytes": snapshot.render().len(),
            "snapshot_build": snapshot_build,
            "raw_snapshot_clone_included_in_snapshot_build": raw_clone,
            "request_build": request_build,
            "plan_parse_three_actions": plan_parse,
            "engine_run_two_steps_with_zero_latency_backend_and_planner": engine_run,
            "engine_steps_per_run": steps_per_run,
            "engine_run_two_steps_with_receipts": engine_run_with_receipts,
            "receipt_snapshot_digest": snapshot_digest_cost,
            "element_selection": select_cost,
            "model_bytes_per_step_with_selection": selected_bytes,
            "second_step_request_bytes_full": full_second_total,
            "second_step_new_bytes_full": full_second_fresh,
            "second_step_request_bytes_with_changes": changed_second_total,
            "second_step_new_bytes_with_changes": changed_second_fresh,
            "engine_run_two_steps_with_changes": engine_run_with_changes,
            "engine_steps_per_run_with_changes": changed_run.steps.len(),
        }
    });
    let text = serde_json::to_string_pretty(&report).unwrap_or_default();
    println!("{text}");
    if let Some(path) = write_path
        && let Err(error) = std::fs::write(&path, format!("{text}\n"))
    {
        eprintln!("could not write {path}: {error}");
        std::process::exit(1);
    }
}
