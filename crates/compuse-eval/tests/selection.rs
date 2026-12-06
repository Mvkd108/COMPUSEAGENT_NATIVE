use compuse_agent::{RunLimits, SelectionPolicy};
use compuse_eval::{OraclePlanner, SuiteReport, Task, run_suite_dense, suite};

fn run(distractors: usize, selection: Option<SelectionPolicy>) -> SuiteReport {
    let tasks = suite();
    let limits = RunLimits {
        selection,
        ..RunLimits::default()
    };
    run_suite_dense(
        "oracle",
        &tasks,
        &mut |task: &Task| OraclePlanner::new(task.id),
        limits,
        distractors,
    )
}

fn line(label: &str, report: &SuiteReport) {
    let more: usize = report.tasks.iter().map(|task| task.more_requests).sum();
    let calls: usize = report.tasks.iter().map(|task| task.planner_calls).sum();
    println!(
        "{label:<34} success {:.3}  planner calls {calls:>3}  more {more:>2}  request bytes {:>7}  per call {:>7.0}",
        report.success_rate, report.total_request_bytes, report.mean_request_bytes_per_call
    );
}

#[test]
fn the_selector_cuts_bytes_on_dense_screens_without_losing_tasks() {
    let plain = run(0, None);
    line("plain, no selection", &plain);
    let plain_selected = run(0, Some(SelectionPolicy::default()));
    line("plain, selection", &plain_selected);
    assert_eq!(
        plain.total_request_bytes,
        plain_selected.total_request_bytes
    );
    for distractors in [100, 200, 400] {
        let full = run(distractors, None);
        let selected = run(distractors, Some(SelectionPolicy::default()));
        line(&format!("dense {distractors}, no selection"), &full);
        line(&format!("dense {distractors}, selection"), &selected);
        let failed: Vec<_> = selected
            .tasks
            .iter()
            .zip(&full.tasks)
            .filter(|(with, without)| with.succeeded != without.succeeded)
            .map(|(with, _)| with.id)
            .collect();
        assert!(failed.is_empty(), "{failed:?}");
        assert!(selected.total_request_bytes * 2 < full.total_request_bytes);
    }
}
