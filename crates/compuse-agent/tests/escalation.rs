mod support;

use compuse_agent::{Engine, EscalatingPlanner, Escalation, Planner, Policy, RunLimits};
use compuse_contracts::OperationOutcome;
use support::{FakeApp, RecordingConfirmer, ScriptedPlanner};

const SEARCH: &str = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"rust"},{"do":"invoke","ref":"e4"}]}"#;
const DONE_S3: &str = r#"{"snapshot":"s3","status":"done","actions":[]}"#;
const GIVE_UP_S1: &str = r#"{"snapshot":"s1","status":"give_up","actions":[]}"#;
const BAD_REF_S1: &str =
    r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e99"}]}"#;

fn engine(
    cheap: &[&str],
    frontier: &[&str],
) -> Engine<FakeApp, EscalatingPlanner<ScriptedPlanner, ScriptedPlanner>, RecordingConfirmer> {
    Engine::new(
        FakeApp::new(),
        EscalatingPlanner::new(ScriptedPlanner::new(cheap), ScriptedPlanner::new(frontier)),
        RecordingConfirmer::answering(false),
        Policy::new(["notes.exe"]),
        RunLimits::default(),
    )
}

#[test]
fn a_rejected_plan_sends_only_the_next_step_to_the_frontier_model() {
    let mut engine = engine(&[BAD_REF_S1, DONE_S3], &[SEARCH]);
    let report = engine.run("search notes for rust");
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    let (app, planner, _) = engine.into_parts();
    assert_eq!(app.query, "rust");
    let stats = planner.escalation_stats().unwrap();
    assert_eq!(stats.cheap_calls, 2);
    assert_eq!(stats.frontier_calls, 1);
    assert_eq!(stats.escalations, 1);
}

#[test]
fn giving_up_is_retried_once_on_the_frontier_model() {
    let mut engine = engine(&[GIVE_UP_S1, DONE_S3], &[SEARCH]);
    let report = engine.run("search notes for rust");
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    let mut engine = engine_both_give_up();
    let report = engine.run("search notes for rust");
    assert_eq!(report.result.outcome(), OperationOutcome::Refused);
}

fn engine_both_give_up()
-> Engine<FakeApp, EscalatingPlanner<ScriptedPlanner, ScriptedPlanner>, RecordingConfirmer> {
    engine(&[GIVE_UP_S1], &[GIVE_UP_S1])
}

#[test]
fn a_planner_error_falls_through_to_the_frontier_model_in_the_same_step() {
    let mut engine = engine(&[], &[SEARCH, DONE_S3]);
    let report = engine.run("search notes for rust");
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    let (_, planner, _) = engine.into_parts();
    let stats = planner.escalation_stats().unwrap();
    assert_eq!(stats.frontier_calls, 2);
}

#[test]
fn escalation_becomes_sticky_after_repeated_trouble() {
    let mut planner = EscalatingPlanner::new(
        ScriptedPlanner::new(&[BAD_REF_S1, BAD_REF_S1]),
        ScriptedPlanner::new(&[SEARCH, SEARCH, SEARCH]),
    );
    let request = compuse_agent::PlannerRequest {
        system: "",
        text: String::new(),
        earlier: Vec::new(),
    };
    for _ in 0..2 {
        planner.plan(&request).unwrap();
        assert!(planner.escalate(Escalation::Rejected));
        assert!(!planner.escalate(Escalation::Rejected));
        planner.plan(&request).unwrap();
        assert!(!planner.escalate(Escalation::NoEffect));
    }
    planner.plan(&request).unwrap();
    let stats = planner.escalation_stats().unwrap();
    assert_eq!(stats.cheap_calls, 2);
    assert_eq!(stats.frontier_calls, 3);
}

#[test]
fn a_plain_planner_never_escalates() {
    let mut planner = ScriptedPlanner::new(&[]);
    assert!(!planner.escalate(Escalation::GaveUp));
    assert!(planner.escalation_stats().is_none());
}
