mod support;

use compuse_agent::{
    Engine, Policy, RecipeBook, RecipeStep, RunLimits, StoredAction, TargetSignature,
    normalize_task,
};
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
fn a_learned_recipe_generalises_to_new_values_without_the_model() {
    let memory = learned_search();
    assert_eq!(memory.recipes()[0].slots, ["rust"]);
    let mut engine = build(FakeApp::new(), &[], false, memory);
    let report = engine.run("Search my notes for  Budget");
    assert_eq!(
        report.result.outcome(),
        OperationOutcome::Committed,
        "{:?}",
        report.steps
    );
    assert!(report.steps.iter().all(|step| step.from_memory));
    let memory = engine.take_memory().unwrap();
    assert_eq!(memory.recipes().len(), 1);
    assert_eq!(memory.recipes()[0].successes, 2);
    let (app, planner, _) = engine.into_parts();
    assert!(planner.requests.is_empty());
    assert_eq!(app.query, "Budget");
}

fn todo_delete_book() -> RecipeBook {
    let mut book = RecipeBook::default();
    book.record(
        "Delete the todo \"Old task\".",
        "todo",
        vec![RecipeStep {
            action: StoredAction::Invoke,
            target: Some(TargetSignature {
                role: "button".to_owned(),
                name: "Delete Old task".to_owned(),
                occurrence: 0,
            }),
        }],
    );
    book
}

#[test]
fn slots_rename_targets_and_only_match_the_same_template() {
    let book = todo_delete_book();
    assert_eq!(book.recipes()[0].slots, ["Old task"]);
    let bound = book.find("Delete the todo \"Groceries\".", "TODO").unwrap();
    assert_eq!(
        bound.steps[0].target.as_ref().unwrap().name,
        "Delete Groceries"
    );
    assert!(
        book.find("Rename the todo \"Groceries\".", "todo")
            .is_none()
    );
    assert!(
        book.find("Delete the todo \"Groceries\".", "notes")
            .is_none()
    );
    assert!(book.find("Delete the todo \"x\".", "todo").is_none());
    assert!(
        book.find("Delete the todo \"Old task\".", "todo")
            .unwrap()
            .steps[0]
            .target
            .as_ref()
            .unwrap()
            .name
            == "Delete Old task"
    );
}

#[test]
fn templates_need_enough_fixed_words() {
    let mut book = RecipeBook::default();
    book.record(
        "\"Call mum\"",
        "todo",
        vec![RecipeStep {
            action: StoredAction::SetValue {
                text: "Call mum".to_owned(),
            },
            target: None,
        }],
    );
    assert!(book.recipes()[0].slots.is_empty());
    assert!(book.find("\"Pay rent\"", "todo").is_none());
}

#[test]
fn recipe_books_from_before_slots_still_load() {
    let old = r#"{"recipes":[{"task":"search my notes for rust","application":"notes.exe","steps":[],"successes":1}]}"#;
    let book: RecipeBook = serde_json::from_str(old).unwrap();
    assert!(book.recipes()[0].slots.is_empty());
}
