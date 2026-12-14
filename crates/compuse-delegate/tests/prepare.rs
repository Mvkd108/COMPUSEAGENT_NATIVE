use std::path::Path;
use std::time::Duration;

use compuse_companion::{Artifact, Brief};
use compuse_delegate::{
    Executor, Job, JobReport, JobStatus, LocalFilePreparer, Output, PrepareResult, Preparer,
    run_chained,
};

struct RecordingExecutor {
    called: std::cell::Cell<bool>,
}

impl Executor for RecordingExecutor {
    fn name(&self) -> &str {
        "stub"
    }

    fn arguments(&self) -> Vec<String> {
        Vec::new()
    }

    fn program(&self) -> &Path {
        Path::new("stub")
    }

    fn interpret(&self, _: &Output, job: &Job) -> JobReport {
        JobReport {
            executor: "stub".to_owned(),
            status: JobStatus::Drafted,
            summary: Some(job.prompt.clone()),
            session: None,
            cost_usd: None,
            workspace: job.workspace.clone(),
        }
    }

    fn run(&self, job: &Job) -> JobReport {
        self.called.set(true);
        JobReport {
            executor: "stub".to_owned(),
            status: JobStatus::Drafted,
            summary: Some(job.prompt.clone()),
            session: None,
            cost_usd: None,
            workspace: job.workspace.clone(),
        }
    }
}

struct FailingPreparer;

impl Preparer for FailingPreparer {
    fn prepare(&mut self, _: &Brief, _: &Path) -> PrepareResult {
        PrepareResult::Failed("download timed out".to_owned())
    }
}

#[test]
fn chained_prepare_stages_local_files_and_enriches_brief() {
    let base = std::env::temp_dir().join(format!("compuse-prepare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let source_dir = base.join("src");
    let workspace = base.join("job");
    std::fs::create_dir_all(&source_dir).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();

    let clip = source_dir.join("raw.mp4");
    std::fs::write(&clip, b"raw-video-bytes").unwrap();

    let brief = Brief {
        goal: "Cut to 60s".to_owned(),
        requested_by: Some("Alex".to_owned()),
        due_ms: None,
        context: Vec::new(),
        artifacts: vec![Artifact::File(clip.to_string_lossy().into_owned())],
        acceptance: "60s cut".to_owned(),
        confirm_before: vec!["sending to Alex".to_owned()],
    };

    let mut preparer = LocalFilePreparer;
    let executor = RecordingExecutor {
        called: std::cell::Cell::new(false),
    };
    let report = run_chained(
        &mut preparer,
        &executor,
        &brief,
        workspace.clone(),
        Duration::from_secs(30),
    );

    assert_eq!(report.status, JobStatus::Drafted);
    assert!(executor.called.get());
    assert!(workspace.join("raw.mp4").is_file());
    assert!(
        report
            .summary
            .as_deref()
            .unwrap()
            .contains("Prepared in workspace:")
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn failed_prepare_never_starts_executor() {
    let brief = Brief {
        goal: "Cut to 60s".to_owned(),
        requested_by: None,
        due_ms: None,
        context: Vec::new(),
        artifacts: Vec::new(),
        acceptance: "60s cut".to_owned(),
        confirm_before: Vec::new(),
    };
    let mut preparer = FailingPreparer;
    let executor = RecordingExecutor {
        called: std::cell::Cell::new(false),
    };
    let report = run_chained(
        &mut preparer,
        &executor,
        &brief,
        std::env::temp_dir(),
        Duration::from_secs(30),
    );

    assert!(!executor.called.get());
    assert!(
        matches!(report.status, JobStatus::NotStarted(ref reason) if reason.contains("download timed out"))
    );
}
