use compuse_companion::{
    Acceptance, Artifact, AttentionPolicy, Author, Clock, Companion, Contract, ItemKind,
    ItemStatus, Method, Observation, PartStat, SourceKind, find_contract, format_utc, parse_utc,
};

const MONDAY_9AM: u64 = 1_796_029_200_000;
const HOUR: u64 = 3_600_000;

fn alex(at: u64, text: &str) -> Observation {
    Observation::new(
        at,
        SourceKind::Screen,
        "WhatsApp",
        "Alex",
        Author::Other("Alex".to_owned()),
        text,
    )
}

fn me(at: u64, text: &str, file: &str) -> Observation {
    Observation::new(
        at,
        SourceKind::Screen,
        "WhatsApp",
        "Alex",
        Author::User,
        text,
    )
    .with_artifact(Artifact::File(file.to_owned()))
}

fn request(uid: &str, deliverable: &str, due: &str, acceptance: Vec<Acceptance>) -> Contract {
    Contract {
        method: Method::Request,
        uid: uid.to_owned(),
        deliverable: Some(deliverable.to_owned()),
        due: Some(due.to_owned()),
        acceptance,
        partstat: None,
    }
}

fn companion() -> Companion {
    Companion::new(Clock::default(), AttentionPolicy::default())
}

#[test]
fn utc_times_round_trip_and_reject_impossible_dates() {
    assert_eq!(parse_utc("2026-11-30T09:00:00Z"), Some(MONDAY_9AM));
    assert_eq!(parse_utc("2026-11-30T09:00Z"), Some(MONDAY_9AM));
    assert_eq!(format_utc(MONDAY_9AM), "2026-11-30T09:00:00Z");
    assert_eq!(
        parse_utc("2028-02-29T00:00:00Z").map(format_utc).as_deref(),
        Some("2028-02-29T00:00:00Z")
    );
    for bad in [
        "2026-02-30T09:00:00Z",
        "2026-11-30T24:00:00Z",
        "2026-11-30T09:00:00",
        "2026-11-30 09:00:00Z",
        "1969-12-31T23:59:59Z",
        "next friday",
    ] {
        assert_eq!(parse_utc(bad), None, "{bad}");
    }
}

#[test]
fn a_contract_line_round_trips_and_malformed_ones_are_ignored() {
    let contract = request(
        "job-7",
        "60-second cut of the launch video",
        "2026-12-04T17:00:00Z",
        vec![Acceptance::FileExtension("mp4".to_owned())],
    );
    let text = format!("Can you do the cut?\n{}", contract.line());
    assert_eq!(find_contract(&text), Some(contract));
    for bad in [
        r#"compuse-contract: {"method":"REQUEST","uid":"x","due":"2026-12-04T17:00:00Z"}"#,
        r#"compuse-contract: {"method":"REQUEST","uid":"x","deliverable":"d","due":"Friday"}"#,
        r#"compuse-contract: {"method":"DELETE","uid":"x"}"#,
        r#"compuse-contract: {"method":"REPLY","uid":"x"}"#,
        r#"compuse-contract: {"method":"REQUEST","uid":"","deliverable":"d"}"#,
        "compuse-contract: not json",
    ] {
        assert_eq!(find_contract(bad), None, "{bad}");
    }
    let huge = format!(
        r#"compuse-contract: {{"method":"REQUEST","uid":"x","deliverable":"{}"}}"#,
        "a".repeat(3000)
    );
    assert_eq!(find_contract(&huge), None);
}

#[test]
fn a_contracted_request_becomes_one_exact_item_without_a_duplicate_from_the_prose() {
    let mut companion = companion();
    let contract = request(
        "job-7",
        "60-second cut of the launch video",
        "2026-12-04T17:00:00Z",
        vec![Acceptance::FileExtension("mp4".to_owned())],
    );
    let text = format!(
        "Hey! Could you send me the 60s cut by end of week?\n{}",
        contract.line()
    );
    let created = companion.observe(&alex(MONDAY_9AM, &text));
    let requests: Vec<_> = companion
        .world()
        .items()
        .filter(|item| item.kind == ItemKind::Request)
        .collect();
    assert_eq!(requests.len(), 1);
    let item = requests[0];
    assert!(created.contains(&item.id));
    assert_eq!(item.summary, "60-second cut of the launch video");
    assert_eq!(item.due_ms, parse_utc("2026-12-04T17:00:00Z"));
    assert!((item.confidence - 1.0).abs() < f32::EPSILON);
    assert_eq!(item.contract.as_ref().unwrap().uid, "job-7");
}

#[test]
fn a_delivery_that_misses_the_terms_keeps_the_request_open_and_says_why() {
    let mut companion = companion();
    let contract = request(
        "job-7",
        "60-second cut",
        "2026-12-04T17:00:00Z",
        vec![Acceptance::FileExtension("mp4".to_owned())],
    );
    companion.observe(&alex(MONDAY_9AM, &contract.line()));
    let id = companion.world().contracted("job-7").unwrap();
    companion.observe(&me(MONDAY_9AM + HOUR, "here you go", "cut-60s.mov"));
    let item = companion.world().item(id).unwrap();
    assert_eq!(item.status, ItemStatus::Open);
    assert!(item.evidence.last().unwrap().contains("a .mp4 file"));
    assert_eq!(item.raised_ms, Some(MONDAY_9AM + HOUR));
    companion.observe(&me(MONDAY_9AM + 2 * HOUR, "mp4 version", "cut-60s.mp4"));
    assert!(matches!(
        companion.world().item(id).unwrap().status,
        ItemStatus::Done { .. }
    ));
}

#[test]
fn counters_move_the_due_time_and_cancels_close_the_item() {
    let mut companion = companion();
    companion.observe(&alex(
        MONDAY_9AM,
        &request("job-8", "Poster", "2026-12-02T12:00:00Z", Vec::new()).line(),
    ));
    let id = companion.world().contracted("job-8").unwrap();
    let terms = companion
        .world()
        .item(id)
        .unwrap()
        .contract
        .clone()
        .unwrap();
    let mut counter = terms.counter(parse_utc("2026-12-03T12:00:00Z").unwrap());
    assert_eq!(counter.method, Method::Counter);
    assert_eq!(
        terms.reply(PartStat::Accepted).partstat,
        Some(PartStat::Accepted)
    );
    counter.uid = "job-8".to_owned();
    companion.observe(&alex(
        MONDAY_9AM + HOUR,
        &format!("ok, Thursday then\n{}", counter.line()),
    ));
    assert_eq!(
        companion.world().item(id).unwrap().due_ms,
        parse_utc("2026-12-03T12:00:00Z")
    );
    let cancel = Contract {
        method: Method::Cancel,
        uid: "job-8".to_owned(),
        deliverable: None,
        due: None,
        acceptance: Vec::new(),
        partstat: None,
    };
    companion.observe(&alex(MONDAY_9AM + 2 * HOUR, &cancel.line()));
    assert!(matches!(
        companion.world().item(id).unwrap().status,
        ItemStatus::Dismissed { .. }
    ));
}

#[test]
fn the_users_own_contract_lines_and_unknown_uids_change_nothing() {
    let mut companion = companion();
    let line = request("job-9", "Logo", "2026-12-04T17:00:00Z", Vec::new()).line();
    companion.observe(&Observation::new(
        MONDAY_9AM,
        SourceKind::Screen,
        "WhatsApp",
        "Alex",
        Author::User,
        &line,
    ));
    assert!(companion.world().contracted("job-9").is_none());
    let stray = Contract {
        method: Method::Cancel,
        uid: "nobody".to_owned(),
        deliverable: None,
        due: None,
        acceptance: Vec::new(),
        partstat: None,
    };
    companion.observe(&alex(MONDAY_9AM, &stray.line()));
    assert_eq!(companion.world().items().count(), 0);
}

struct Job {
    prose: &'static str,
    due: &'static str,
    acceptance: Vec<Acceptance>,
    first_delivery: &'static str,
}

fn jobs() -> Vec<Job> {
    let mp4 = || vec![Acceptance::FileExtension("mp4".to_owned())];
    vec![
        Job {
            prose: "Can you send the 60s cut of the launch video by Friday?",
            due: "2026-12-04T17:00:00Z",
            acceptance: mp4(),
            first_delivery: "launch-60s.mov",
        },
        Job {
            prose: "Could you make the poster for the market? Need it by Wednesday noon.",
            due: "2026-12-02T12:00:00Z",
            acceptance: vec![Acceptance::FileExtension("pdf".to_owned())],
            first_delivery: "poster.pdf",
        },
        Job {
            prose: "Please send the subtitles file asap, ideally before the 3pm call tomorrow.",
            due: "2026-12-01T15:00:00Z",
            acceptance: vec![Acceptance::FileExtension("srt".to_owned())],
            first_delivery: "subtitles.txt",
        },
        Job {
            prose: "Can you do a vertical version for stories when you get a chance this week?",
            due: "2026-12-03T17:00:00Z",
            acceptance: vec![Acceptance::NameContains("9x16".to_owned())],
            first_delivery: "launch-vertical.mp4",
        },
        Job {
            prose: "Could you send the logo files by end of day Thursday?",
            due: "2026-12-03T17:00:00Z",
            acceptance: vec![Acceptance::FileExtension("svg".to_owned())],
            first_delivery: "logo.svg",
        },
        Job {
            prose: "Can you export the thumbnail by Monday morning?",
            due: "2026-12-07T09:00:00Z",
            acceptance: vec![Acceptance::FileExtension("png".to_owned())],
            first_delivery: "thumb.png",
        },
    ]
}

fn messages_from_client(contracted: bool) -> (usize, usize, usize, usize) {
    let mut missed = 0;
    let mut wrong_due = 0;
    let mut revisions = 0;
    for (index, job) in jobs().into_iter().enumerate() {
        let mut companion = companion();
        let text = if contracted {
            let contract = request(
                &format!("job-{index}"),
                job.prose,
                job.due,
                job.acceptance.clone(),
            );
            format!("{}\n{}", job.prose, contract.line())
        } else {
            job.prose.to_owned()
        };
        companion.observe(&alex(MONDAY_9AM, &text));
        let delivery = Artifact::File(job.first_delivery.to_owned());
        let acceptable = job.acceptance.iter().all(|rule| rule.met_by(&delivery));
        let Some(id) = companion
            .world()
            .items()
            .find(|item| item.kind == ItemKind::Request)
            .map(|item| item.id)
        else {
            missed += 1;
            revisions += usize::from(!acceptable);
            continue;
        };
        if companion.world().item(id).unwrap().due_ms != parse_utc(job.due) {
            wrong_due += 1;
        }
        companion.observe(&me(MONDAY_9AM + HOUR, "here it is", job.first_delivery));
        let caught = companion.world().item(id).unwrap().status == ItemStatus::Open;
        if !acceptable && !caught {
            revisions += 1;
        }
    }
    (
        missed,
        wrong_due,
        revisions,
        2 * (missed + wrong_due + revisions),
    )
}

#[test]
fn contracts_remove_the_clarifying_and_revision_messages_on_the_paired_jobs() {
    let prose = messages_from_client(false);
    let contracted = messages_from_client(true);
    eprintln!("prose (missed, wrong due, uncaught bad deliveries, extra messages): {prose:?}");
    eprintln!("contracts: {contracted:?}");
    assert_eq!(contracted, (0, 0, 0, 0));
    assert!(prose.3 >= 4, "{prose:?}");
}

#[test]
fn only_the_requester_can_counter_or_cancel_their_contract() {
    let mut companion = companion();
    companion.observe(&alex(
        MONDAY_9AM,
        &request("job-10", "Poster", "2026-12-02T12:00:00Z", Vec::new()).line(),
    ));
    let id = companion.world().contracted("job-10").unwrap();
    let cancel = Contract {
        method: Method::Cancel,
        uid: "job-10".to_owned(),
        deliverable: None,
        due: None,
        acceptance: Vec::new(),
        partstat: None,
    };
    companion.observe(&Observation::new(
        MONDAY_9AM + HOUR,
        SourceKind::Screen,
        "WhatsApp",
        "Alex",
        Author::Other("Mallory".to_owned()),
        &cancel.line(),
    ));
    assert_eq!(companion.world().item(id).unwrap().status, ItemStatus::Open);
}
