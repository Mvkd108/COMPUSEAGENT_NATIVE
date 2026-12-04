mod support;

use compuse_agent::{
    Condition, ElementQuery, Engine, Goal, GoalError, Policy, RunLimits, TextMatch,
};
use compuse_contracts::{OperationOutcome, VerificationEvidenceKind};
use support::{FakeApp, RecordingConfirmer, ScriptedPlanner};

const SEARCH: &str = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"rust"},{"do":"invoke","ref":"e4"}]}"#;
const DONE: &str = r#"{"snapshot":"s3","status":"done","actions":[]}"#;

fn engine(replies: &[&str]) -> Engine<FakeApp, ScriptedPlanner, RecordingConfirmer> {
    Engine::new(
        FakeApp::new(),
        ScriptedPlanner::new(replies),
        RecordingConfirmer::answering(false),
        Policy::new(["Notes.exe"]),
        RunLimits::default(),
    )
}

fn results_for(term: &str) -> Goal {
    Goal::new(Condition::Exists(ElementQuery {
        role: Some("text".to_owned()),
        name: Some(TextMatch::Contains(format!("results for {term}"))),
        ..ElementQuery::default()
    }))
    .unwrap()
}

fn codes(report: &compuse_agent::RunReport, kind: VerificationEvidenceKind) -> Vec<String> {
    report
        .result
        .evidence()
        .iter()
        .filter(|item| item.kind() == kind)
        .map(|item| item.code().to_owned())
        .collect()
}

#[test]
fn an_observed_goal_commits_without_asking_the_model_again() {
    let mut engine = engine(&[SEARCH, DONE]);
    let report = engine.run_toward("Find my note about rust", &results_for("rust"));
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    assert!(
        codes(
            &report,
            VerificationEvidenceKind::ExternalSideEffectObservation
        )
        .contains(&"goal_observed".to_owned())
    );
    let (_, planner, _) = engine.into_parts();
    assert_eq!(planner.requests.len(), 1, "the done reply was never needed");
}

#[test]
fn done_without_the_goal_is_not_committed() {
    let mut engine = engine(&[SEARCH, DONE]);
    let report = engine.run_toward("Find my note about rust", &results_for("python"));
    assert_eq!(report.result.outcome(), OperationOutcome::Indeterminate);
    assert!(
        codes(&report, VerificationEvidenceKind::DiagnosticArtifact)
            .contains(&"goal_not_observed".to_owned())
    );
}

#[test]
fn a_goal_that_already_holds_proves_nothing() {
    let already = Goal::new(Condition::Exists(ElementQuery {
        role: Some("button".to_owned()),
        name: Some(TextMatch::Equals("Delete account".to_owned())),
        ..ElementQuery::default()
    }))
    .unwrap();
    let mut engine = engine(&[SEARCH, DONE]);
    let report = engine.run_toward("Find my note about rust", &already);
    assert_eq!(report.result.outcome(), OperationOutcome::Indeterminate);
    let (app, planner, _) = engine.into_parts();
    assert!(planner.requests.is_empty());
    assert_eq!(app.query, "");
}

#[test]
fn password_fields_never_satisfy_a_goal() {
    let password = Goal::new(Condition::Exists(ElementQuery {
        value: Some(TextMatch::Contains("hunter2".to_owned())),
        ..ElementQuery::default()
    }))
    .unwrap();
    let mut engine = engine(&[SEARCH, DONE]);
    let report = engine.run_toward("Find my note about rust", &password);
    assert_ne!(report.result.outcome(), OperationOutcome::Committed);
}

#[test]
fn goals_from_untrusted_text_are_bounded() {
    let parsed = Goal::parse(
        r#"{"all":[{"exists":{"role":"text","name":{"contains":"results for rust"}}},{"absent":{"name":{"equals":"Error"}}}]}"#,
    )
    .unwrap();
    assert!(matches!(parsed.condition, Condition::All(ref parts) if parts.len() == 2));
    assert_eq!(Goal::parse(r#"{"exists":{}}"#), Err(GoalError::EmptyQuery));
    assert_eq!(Goal::parse(r#"{"all":[]}"#), Err(GoalError::EmptyQuery));
    assert_eq!(
        Goal::parse(r#"{"exists":{"colour":"red"}}"#),
        Err(GoalError::Malformed)
    );
    assert_eq!(Goal::parse("not json"), Err(GoalError::Malformed));
    let many = format!(
        r#"{{"any":[{}]}}"#,
        vec![r#"{"exists":{"role":"text"}}"#; 20].join(",")
    );
    assert_eq!(Goal::parse(&many), Err(GoalError::TooLarge));
    let deep = r#"{"all":[{"all":[{"all":[{"all":[{"all":[{"exists":{"role":"text"}}]}]}]}]}]}"#;
    assert_eq!(Goal::parse(deep), Err(GoalError::TooDeep));
}
