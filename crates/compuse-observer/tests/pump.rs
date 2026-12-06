use std::cell::Cell;
use std::sync::mpsc;

use compuse_agent::{Capabilities, ElementHandle, ElementStates, RawElement, RawSnapshot, Role};
use compuse_observer::{
    Consent, FrameSource, Header, Line, Pump, Signal, lines_from_snapshot, run,
};

fn element(depth: u16, role: Role, name: &str, value: Option<&str>) -> RawElement {
    RawElement {
        handle: ElementHandle::new(vec![u8::try_from(depth).unwrap()]),
        depth,
        role,
        name: name.to_owned(),
        value: value.map(str::to_owned),
        is_password: false,
        states: ElementStates::default(),
        capabilities: Capabilities::NONE,
        bounds: Default::default(),
        automation_id: None,
    }
}

#[test]
fn snapshot_lines_keep_content_leaves_and_skip_chrome() {
    let mut secret = element(2, Role::Edit, "", None);
    secret.is_password = true;
    let snapshot = RawSnapshot {
        application: "Slack".to_owned(),
        elements: vec![
            element(0, Role::Window, "Slack - dm-priya", None),
            element(1, Role::Button, "Send", None),
            element(1, Role::List, "Messages", None),
            element(2, Role::ListItem, "Priya: Did you rotate the keys?", None),
            element(3, Role::Text, "Priya", None),
            element(3, Role::Text, "Did you rotate the keys?", None),
            element(2, Role::ListItem, "yes, done", None),
            element(2, Role::ListItem, "yes, done", None),
            element(1, Role::Edit, "Message", Some("draft reply")),
            secret,
        ],
    };
    let lines = lines_from_snapshot(&snapshot);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "Priya",
            "Did you rotate the keys?",
            "yes, done",
            "draft reply",
            ""
        ]
    );
    assert!(lines[4].is_password);
    assert!(lines[..4].iter().all(|line| !line.is_password));
}

struct FakeWindow {
    header: Header,
    lines: Vec<Line>,
    reads: Cell<u32>,
}

impl FakeWindow {
    fn new(app: &str, title: &str) -> Self {
        Self {
            header: Header {
                app: app.to_owned(),
                window_title: title.to_owned(),
                container: title.to_owned(),
                excluded_from_capture: false,
            },
            lines: Vec::new(),
            reads: Cell::new(0),
        }
    }
}

impl FrameSource for FakeWindow {
    fn header(&mut self) -> Option<Header> {
        Some(self.header.clone())
    }

    fn lines(&mut self) -> Option<Vec<Line>> {
        self.reads.set(self.reads.get() + 1);
        Some(self.lines.clone())
    }
}

fn consent_for(app: &str) -> Consent {
    let mut consent = Consent::default();
    consent.allow(app);
    consent
}

#[test]
fn a_burst_of_changes_is_read_once_after_it_goes_quiet() {
    let mut window = FakeWindow::new("Slack", "dm-priya");
    window.lines = vec![Line::plain("Did you rotate the keys?")];
    let mut pump = Pump::new(consent_for("slack"), 300, 2000);
    for at in [0, 50, 100, 150] {
        assert!(pump.signal(Signal::Changed, at, &mut window).is_empty());
        assert!(pump.poll(at, &mut window).is_empty());
    }
    assert_eq!(window.reads.get(), 0);
    assert_eq!(pump.next_deadline(), Some(450));
    let out = pump.poll(450, &mut window);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].text, "Did you rotate the keys?");
    assert_eq!(window.reads.get(), 1);
    assert_eq!(pump.stats().reads, 1);
    assert_eq!(pump.stats().signals, 4);
}

#[test]
fn a_window_without_consent_is_never_read() {
    let mut window = FakeWindow::new("Banking", "Accounts");
    window.lines = vec![Line::plain("Balance 4,000")];
    let mut pump = Pump::new(consent_for("slack"), 10, 100);
    pump.signal(Signal::Changed, 0, &mut window);
    assert!(pump.poll(100, &mut window).is_empty());
    assert!(
        pump.signal(
            Signal::Announcement("Payment sent".to_owned()),
            120,
            &mut window
        )
        .is_empty()
    );
    assert_eq!(window.reads.get(), 0);
    assert_eq!(pump.stats().reads_refused, 2);

    let mut private = FakeWindow::new("Slack", "Slack - InPrivate");
    private.lines = vec![Line::plain("secret")];
    let mut pump = Pump::new(consent_for("slack"), 10, 100);
    pump.signal(Signal::Changed, 0, &mut private);
    assert!(pump.poll(100, &mut private).is_empty());
    assert_eq!(private.reads.get(), 0);
}

#[test]
fn pause_stops_reads_until_resume() {
    let mut window = FakeWindow::new("Slack", "dm-priya");
    window.lines = vec![Line::plain("hello")];
    let mut pump = Pump::new(consent_for("slack"), 10, 100);
    pump.signal(Signal::Pause, 0, &mut window);
    pump.signal(Signal::Changed, 0, &mut window);
    assert!(pump.poll(50, &mut window).is_empty());
    assert_eq!(window.reads.get(), 0);
    pump.signal(Signal::Resume, 60, &mut window);
    pump.signal(Signal::Changed, 60, &mut window);
    assert_eq!(pump.poll(80, &mut window).len(), 1);
}

#[test]
fn announcements_become_observations_in_their_own_container() {
    let mut window = FakeWindow::new("Teams", "Chat");
    let mut pump = Pump::new(consent_for("teams"), 10, 100);
    let out = pump.signal(
        Signal::Announcement("Alex: can you send the deck?".to_owned()),
        5,
        &mut window,
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].container, "announcements");
    assert_eq!(window.reads.get(), 0);
}

#[test]
fn the_run_loop_reads_after_quiet_and_stops_on_request() {
    let (signals, receiver) = mpsc::channel();
    let (out, observations) = mpsc::channel();
    let mut window = FakeWindow::new("Slack", "dm-priya");
    window.lines = vec![Line::plain("ship it?"), Line::plain("tomorrow")];
    let mut pump = Pump::new(consent_for("slack"), 5, 50);
    signals.send(Signal::Changed).unwrap();
    signals.send(Signal::Changed).unwrap();
    let clock = Cell::new(0u64);
    let now = || {
        clock.set(clock.get() + 3);
        clock.get()
    };
    let stop = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(200));
        signals.send(Signal::Stop).unwrap();
    });
    let stats = run(&mut pump, &mut window, &receiver, &out, &now);
    stop.join().unwrap();
    let texts: Vec<String> = observations.try_iter().map(|o| o.text).collect();
    assert_eq!(texts, ["ship it?", "tomorrow"]);
    assert_eq!(stats.reads, 1);
    assert_eq!(window.reads.get(), 1);
}

#[test]
fn card_fields_are_dropped_like_passwords() {
    let snapshot = RawSnapshot {
        application: "Browser".to_owned(),
        elements: vec![
            element(1, Role::Edit, "Card number", Some("4242424242424242")),
            element(1, Role::Edit, "CVC", Some("123")),
            element(1, Role::Edit, "Message", Some("hello")),
        ],
    };
    let lines = lines_from_snapshot(&snapshot);
    assert!(
        lines
            .iter()
            .all(|line| !line.text.contains("4242") && line.text != "123")
    );
    assert_eq!(lines.iter().filter(|line| line.is_password).count(), 2);
    assert!(lines.iter().any(|line| line.text == "hello"));
}
