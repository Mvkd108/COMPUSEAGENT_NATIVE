mod support;

use compuse_agent::{
    ChainError, Engine, ObservationBudget, Policy, RawSnapshot, ReceiptLog, RunLimits, Snapshot,
    SnapshotId, TrackRecord, snapshot_digest,
};
use compuse_contracts::OperationOutcome;
use support::{FakeApp, RecordingConfirmer, ScriptedPlanner};

const SEARCH_THEN_DELETE: &str = r#"{"snapshot":"s1","status":"continue","actions":[{"do":"set_value","ref":"e2","text":"rust"},{"do":"invoke","ref":"e4"},{"do":"invoke","ref":"e5"}]}"#;
const DONE: &str = r#"{"snapshot":"s4","status":"done","actions":[]}"#;
const DELETE: &str =
    r#"{"snapshot":"s1","status":"continue","actions":[{"do":"invoke","ref":"e5"}]}"#;
const DELETED: &str = r#"{"snapshot":"s2","status":"done","actions":[]}"#;

fn run(
    replies: &[&str],
    confirm: bool,
    receipts: ReceiptLog,
) -> (ReceiptLog, RecordingConfirmer, OperationOutcome) {
    let mut engine = Engine::new(
        FakeApp::new(),
        ScriptedPlanner::new(replies),
        RecordingConfirmer::answering(confirm),
        Policy::new(["notes.exe"]),
        RunLimits::default(),
    )
    .with_receipts(receipts);
    let outcome = engine
        .run("Search for rust, then delete my account")
        .result
        .outcome();
    let receipts = engine.take_receipts().unwrap();
    let (_, _, confirmer) = engine.into_parts();
    (receipts, confirmer, outcome)
}

#[test]
fn every_action_leaves_a_chained_receipt() {
    let (log, _, outcome) = run(&[SEARCH_THEN_DELETE, DONE], true, ReceiptLog::default());
    assert_eq!(outcome, OperationOutcome::Committed);
    let receipts = log.receipts();
    assert_eq!(receipts.len(), 3);
    let actions: Vec<&str> = receipts
        .iter()
        .map(|receipt| receipt.action.as_str())
        .collect();
    assert_eq!(actions, ["set_value", "invoke", "invoke"]);
    assert_eq!(receipts[0].previous, "0".repeat(64));
    assert_eq!(receipts[1].previous, receipts[0].digest);
    assert_eq!(receipts[2].previous, receipts[1].digest);
    assert!(receipts.iter().all(|receipt| receipt.outcome == "verified"));
    assert!(receipts.iter().all(|receipt| receipt.after.is_some()));
    assert_ne!(receipts[2].before, receipts[2].after.clone().unwrap());
    let confirmed: Vec<bool> = receipts.iter().map(|receipt| receipt.confirmed).collect();
    assert_eq!(confirmed, [false, false, true]);
    assert_eq!(receipts[2].risk, "destructive");
    assert_eq!(log.verify(), Ok(()));
}

#[test]
fn receipts_hold_no_typed_text_or_labels() {
    let (log, _, _) = run(&[SEARCH_THEN_DELETE, DONE], true, ReceiptLog::default());
    let text = serde_json::to_string(&log).unwrap();
    for secret in [
        "rust",
        "Delete account",
        "Search notes",
        "hunter2",
        "Password",
    ] {
        assert!(!text.contains(secret), "receipt log leaked {secret}");
    }
}

#[test]
fn tampering_breaks_the_chain() {
    let (log, _, _) = run(&[SEARCH_THEN_DELETE, DONE], true, ReceiptLog::default());
    let mut value = serde_json::to_value(&log).unwrap();
    value["receipts"][1]["outcome"] = "failed".into();
    let edited: ReceiptLog = serde_json::from_value(value).unwrap();
    assert_eq!(edited.verify(), Err(ChainError::Digest(1)));

    let mut value = serde_json::to_value(&log).unwrap();
    value["receipts"].as_array_mut().unwrap().remove(1);
    value["receipts"][1]["sequence"] = 1.into();
    let cut: ReceiptLog = serde_json::from_value(value).unwrap();
    assert_eq!(cut.verify(), Err(ChainError::Link(1)));

    let path = std::env::temp_dir().join(format!("compuse-receipts-{}.json", std::process::id()));
    edited.save(&path).unwrap();
    assert!(ReceiptLog::load(&path).is_err());
    log.save(&path).unwrap();
    assert_eq!(ReceiptLog::load(&path).unwrap(), log);
    let _ = std::fs::remove_file(&path);
    assert_eq!(ReceiptLog::load(&path).unwrap(), ReceiptLog::default());
}

#[test]
fn confirmations_carry_the_track_record_but_still_ask() {
    let mut log = ReceiptLog::default();
    for _ in 0..3 {
        let (next, confirmer, outcome) = run(&[DELETE, DELETED], true, log);
        assert_eq!(outcome, OperationOutcome::Committed);
        assert_eq!(confirmer.asked.len(), 1);
        log = next;
    }
    let (log, confirmer, outcome) = run(&[DELETE, DELETED], false, log);
    assert_eq!(outcome, OperationOutcome::Refused);
    assert_eq!(confirmer.asked.len(), 1);
    assert_eq!(
        confirmer.records,
        [TrackRecord {
            approved: 3,
            verified: 3,
            declined: 0,
            failed: 0,
        }]
    );
    let (_, confirmer, _) = run(&[DELETE, DELETED], true, log);
    assert_eq!(confirmer.records[0].declined, 1);
    assert_eq!(confirmer.asked.len(), 1);
}

#[test]
fn password_values_never_reach_a_digest() {
    let snapshot_with = |secret: &str| {
        let mut app = FakeApp::new();
        let mut raw: RawSnapshot = compuse_agent::Backend::snapshot(&mut app).unwrap();
        for element in &mut raw.elements {
            if element.is_password {
                element.value = Some(secret.to_owned());
                element.name = format!("Password {secret}");
            }
        }
        Snapshot::build(SnapshotId(1), raw, ObservationBudget::default())
    };
    assert_eq!(
        snapshot_digest(&snapshot_with("hunter2")),
        snapshot_digest(&snapshot_with("correct horse"))
    );
}
