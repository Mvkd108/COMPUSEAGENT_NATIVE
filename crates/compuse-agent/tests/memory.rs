mod support;

use compuse_agent::{Engine, Policy, RecipeBook, RunLimits, normalize_task};
use compuse_contracts::OperationOutcome;
use support::{FakeApp, RecordingConfirmer, ScriptedPlanner};

const SEARCH_PLAN: &str = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"rust"},{"do":"invoke","ref":"e4"}]}"#;

fn build(
    app: FakeApp,
    replies: &[&str],
    confirm: bool,
    memory: RecipeBook,
) -> Engine<FakeApp, ScriptedPlanner, RecordingConfirmer> {
    Engine::new(
        app,
        ScriptedPlanner::new(replies),
        RecordingConfirmer::answering(confirm),
        Policy::new(["notes.exe"]),
        RunLimits::default(),
    )
    .with_memory(memory)
}

fn learned_search() -> RecipeBook {
    let mut engine = build(
        FakeApp::new(),
        &[
            SEARCH_PLAN,
            r#"{"snapshot":"s3","status":"done","actions":[]}"#,
        ],
        false,
        RecipeBook::default(),
    );
    let report = engine.run("Search my notes for rust");
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    engine.take_memory().unwrap()
}

#[test]
fn committed_runs_become_recipes_and_replay_without_the_model() {
    let memory = learned_search();
    assert_eq!(memory.recipes().len(), 1);
    assert_eq!(
        memory.recipes()[0].task,
        normalize_task("  search MY notes   for rust ")
    );
    assert_eq!(memory.recipes()[0].steps.len(), 2);

    let mut engine = build(FakeApp::new(), &[], false, memory);
    let report = engine.run("search my notes for RUST");
    assert_eq!(
        report.result.outcome(),
        OperationOutcome::Committed,
        "{:?}",
        report.steps
    );
    assert!(
        report
            .steps
            .iter()
            .all(|step| step.from_memory && step.request_bytes == 0)
    );
    let memory = engine.take_memory().unwrap();
    assert_eq!(memory.recipes()[0].successes, 2);
    let (app, planner, _) = engine.into_parts();
    assert!(planner.requests.is_empty());
    assert_eq!(app.results.as_deref(), Some("4 results for rust"));
}

#[test]
fn a_changed_interface_abandons_replay_and_falls_back_to_the_model() {
    let memory = learned_search();
    let mut app = FakeApp::new();
    app.search_label = "Find";
    let fallback = [
        r#"{"snapshot":"s2","status":"continue","actions":[{"do":"invoke","ref":"e4"}]}"#,
        r#"{"snapshot":"s3","status":"done","actions":[]}"#,
    ];
    let mut engine = build(app, &fallback, false, memory);
    let report = engine.run("Search my notes for rust");
    assert_eq!(
        report.result.outcome(),
        OperationOutcome::Committed,
        "{:?}",
        report.steps
    );
    let sources: Vec<bool> = report.steps.iter().map(|step| step.from_memory).collect();
    assert_eq!(sources, [true, false, false]);
    let (_, planner, _) = engine.into_parts();
    assert_eq!(planner.requests.len(), 2);
}

#[test]
fn replayed_risky_actions_still_need_confirmation() {
    let delete = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e5"}]}"#;
    let mut engine = build(
        FakeApp::new(),
        &[delete, r#"{"snapshot":"s2","status":"done","actions":[]}"#],
        true,
        RecipeBook::default(),
    );
    assert_eq!(
        engine.run("Delete my account").result.outcome(),
        OperationOutcome::Committed
    );
    let memory = engine.take_memory().unwrap();

    let mut engine = build(FakeApp::new(), &[], false, memory);
    let report = engine.run("Delete my account");
    assert_eq!(
        report.result.refusal().map(|refusal| refusal.code()),
        Some("confirmation_declined")
    );
    let (app, planner, confirmer) = engine.into_parts();
    assert!(!app.account_deleted);
    assert!(planner.requests.is_empty());
    assert_eq!(confirmer.asked.len(), 1);
}

#[test]
fn failed_runs_are_not_remembered_and_books_persist() {
    let mut engine = build(
        FakeApp::new(),
        &[r#"{"snapshot":"s1","status":"give_up","actions":[]}"#],
        false,
        RecipeBook::default(),
    );
    engine.run("Search my notes for rust");
    assert!(engine.take_memory().unwrap().recipes().is_empty());

    let memory = learned_search();
    let path = std::env::temp_dir().join(format!("compuse-memory-{}.json", std::process::id()));
    memory.save(&path).unwrap();
    assert_eq!(RecipeBook::load(&path).unwrap(), memory);
    let _ = std::fs::remove_file(&path);
    assert_eq!(RecipeBook::load(&path).unwrap(), RecipeBook::default());
}

#[test]
fn parameterized_recipe_replays_new_slot_value_without_calling_the_model() {
    let memory = learned_search();
    let mut engine = build(FakeApp::new(), &[], false, memory);
    let report = engine.run("Search my notes for python");
    assert_eq!(report.result.outcome(), OperationOutcome::Committed);
    assert!(report.steps.iter().all(|step| step.from_memory));
}
