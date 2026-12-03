use compuse_companion::{AttentionPolicy, Author, Clock, Companion, ItemKind};
use compuse_observer::{Consent, Debouncer, Line, Observer, TextFrame};

const MONDAY_9AM: u64 = 1_796_029_200_000;

fn alex(text: &str) -> Line {
    Line {
        text: text.to_owned(),
        author: Some("Alex".to_owned()),
        from_user: false,
        is_password: false,
    }
}

fn me(text: &str) -> Line {
    Line {
        text: text.to_owned(),
        author: None,
        from_user: true,
        is_password: false,
    }
}

fn frame(at_ms: u64, lines: Vec<Line>) -> TextFrame {
    TextFrame {
        at_ms,
        app: "WhatsApp.exe".to_owned(),
        window_title: "WhatsApp".to_owned(),
        container: "Alex".to_owned(),
        excluded_from_capture: false,
        lines,
    }
}

fn observer() -> Observer {
    let mut consent = Consent::default();
    consent.allow("whatsapp.exe");
    Observer::new(consent)
}

#[test]
fn rereading_a_growing_transcript_emits_each_message_once() {
    let mut observer = observer();
    let first = observer.ingest(&frame(MONDAY_9AM, vec![alex("hey!"), me("hi")]));
    assert_eq!(first.len(), 2);
    assert_eq!(first[1].author, Author::User);
    let again = observer.ingest(&frame(
        MONDAY_9AM + 60_000,
        vec![
            alex("hey!"),
            me("hi"),
            alex("Can you cut this to 60 seconds? Need it by Friday"),
        ],
    ));
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].author, Author::Other("Alex".to_owned()));
    let scrolled = observer.ingest(&frame(
        MONDAY_9AM + 120_000,
        vec![
            me("hi"),
            alex("Can you cut this to 60 seconds? Need it by Friday"),
        ],
    ));
    assert!(scrolled.is_empty());
    let stats = observer.stats();
    assert!(stats.bytes_emitted * 2 < stats.bytes_seen, "{stats:?}");
}

#[test]
fn the_same_words_from_two_people_are_two_messages() {
    let mut observer = observer();
    let out = observer.ingest(&frame(MONDAY_9AM, vec![alex("ok"), me("ok")]));
    assert_eq!(out.len(), 2);
}

#[test]
fn consent_rules_are_enforced_before_anything_is_read() {
    let mut observer = observer();
    let mut slack = frame(MONDAY_9AM, vec![alex("Can you send the deck?")]);
    slack.app = "slack.exe".to_owned();
    assert!(observer.ingest(&slack).is_empty());

    let mut private = frame(MONDAY_9AM, vec![alex("secret plans?")]);
    private.window_title = "Search - InPrivate - Microsoft Edge".to_owned();
    assert!(observer.ingest(&private).is_empty());

    let mut excluded = frame(MONDAY_9AM, vec![alex("protected content")]);
    excluded.excluded_from_capture = true;
    assert!(observer.ingest(&excluded).is_empty());

    observer.consent_mut().pause();
    assert!(
        observer
            .ingest(&frame(MONDAY_9AM, vec![alex("paused?")]))
            .is_empty()
    );
    observer.consent_mut().resume();
    assert_eq!(
        observer
            .ingest(&frame(MONDAY_9AM, vec![alex("resumed")]))
            .len(),
        1
    );
    observer.consent_mut().revoke("WhatsApp.exe");
    assert!(
        observer
            .ingest(&frame(MONDAY_9AM, vec![alex("revoked")]))
            .is_empty()
    );
    assert_eq!(observer.stats().frames_refused, 5);
}

#[test]
fn password_lines_are_dropped_and_secrets_redacted() {
    let mut observer = observer();
    let token = format!("ghp_{}", "Zq3k8Lm2Np7Rt5Vx9Bc4Df6Gh1Jk0Wy");
    let out = observer.ingest(&frame(
        MONDAY_9AM,
        vec![
            Line {
                text: "hunter2".to_owned(),
                author: None,
                from_user: true,
                is_password: true,
            },
            alex(&format!("use this token {token}")),
        ],
    ));
    assert_eq!(out.len(), 1);
    assert!(!out[0].text.contains(&token));
    assert!(
        !out.iter()
            .any(|observation| observation.text.contains("hunter2"))
    );
    assert_eq!(observer.stats().password_lines_dropped, 1);
}

#[test]
fn frames_feed_the_companion_end_to_end() {
    let mut observer = observer();
    let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
    let mut created = Vec::new();
    for observation in observer.ingest(&frame(
        MONDAY_9AM,
        vec![alex(
            "Can you cut this to 60 seconds and add captions? Need it by Friday",
        )],
    )) {
        created.extend(companion.observe(&observation));
    }
    assert_eq!(created.len(), 1);
    let item = companion.world().item(created[0]).unwrap();
    assert_eq!(item.kind, ItemKind::Request);
    assert_eq!(item.counterpart.as_deref(), Some("Alex"));
    assert_eq!(item.app, "WhatsApp.exe");
}

#[test]
fn the_debouncer_waits_for_quiet_but_not_forever() {
    let mut debouncer = Debouncer::new(300, 2000);
    assert!(debouncer.is_idle());
    debouncer.mark("Alex", 0);
    debouncer.mark("Alex", 200);
    assert!(debouncer.due(400).is_empty());
    assert_eq!(debouncer.next_deadline(), Some(500));
    assert_eq!(debouncer.due(500), ["Alex"]);
    assert!(debouncer.is_idle());
    for at in (1000..4000).step_by(100) {
        debouncer.mark("busy", at);
        if !debouncer.due(at).is_empty() {
            assert_eq!(at, 3000);
            return;
        }
    }
    panic!("a constantly changing subtree must still be read after max_wait");
}
