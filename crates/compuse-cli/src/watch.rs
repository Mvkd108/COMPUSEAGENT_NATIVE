use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use compuse_companion::{AttentionPolicy, Clock, Companion, Intervention, InterventionKind};
use compuse_mcp::Stdio;
use compuse_observer::{Consent, Observation, PumpStats};
use compuse_outbox::{Delivery, Destination, Digest, Outbox};
use serde_json::Map;

use crate::args::Arguments;
use crate::companion::{ask, printable};
use crate::sessions::now_ms;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FollowStats {
    pub observations: u64,
    pub items: u64,
    pub interventions: u64,
}

pub fn render(intervention: &Intervention) -> String {
    let kind = match intervention.kind {
        InterventionKind::Interrupt => "now",
        InterventionKind::WhileYouAreHere => "here",
        InterventionKind::Queue => "later",
    };
    let offers: Vec<String> = intervention
        .offers
        .iter()
        .map(|offer| format!("{offer:?}").to_lowercase())
        .collect();
    format!(
        "[{kind}] {} ({})",
        printable(&intervention.message),
        offers.join(", ")
    )
}

pub fn follow(
    observations: &Receiver<Observation>,
    companion: &mut Companion,
    keep_going: &dyn Fn() -> bool,
    now_ms: &dyn Fn() -> u64,
    show: &mut dyn FnMut(&[Intervention]),
) -> FollowStats {
    let mut stats = FollowStats::default();
    while keep_going() {
        match observations.recv_timeout(Duration::from_secs(1)) {
            Ok(observation) => {
                stats.observations += 1;
                stats.items += companion.observe(&observation).len() as u64;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let interventions = companion.review(now_ms(), None);
        if !interventions.is_empty() {
            stats.interventions += interventions.len() as u64;
            show(&interventions);
        }
    }
    stats
}

type Stopper = Box<dyn FnOnce() -> PumpStats>;

fn consent_for(app: &str) -> Result<Consent, String> {
    let question = format!(
        "Watch the text of {} until you stop? It stays in memory on this machine; password fields are never read.",
        printable(app)
    );
    if !ask(&question) {
        return Err("not watching".to_owned());
    }
    let mut consent = Consent::default();
    consent.allow(app);
    Ok(consent)
}

#[cfg(windows)]
fn start(delay: u64, out: Sender<Observation>) -> Result<Stopper, String> {
    eprintln!("Focus the window to watch; picking it in {delay} s.");
    std::thread::sleep(Duration::from_secs(delay));
    let target = compuse_windows::WindowTarget::foreground().map_err(|error| error.to_string())?;
    let consent = consent_for(target.image_name())?;
    let watcher = compuse_windows::WindowWatcher::start(
        target.raw_handle(),
        consent,
        compuse_windows::WatchTiming::default(),
        out,
    )
    .map_err(|error| error.to_string())?;
    Ok(Box::new(move || watcher.stop()))
}

#[cfg(target_os = "macos")]
fn start(delay: u64, out: Sender<Observation>) -> Result<Stopper, String> {
    eprintln!("Bring the app to watch to the front; picking it in {delay} s.");
    std::thread::sleep(Duration::from_secs(delay));
    let (pid, app) = {
        let backend =
            compuse_macos::MacBackend::attach_frontmost().map_err(|error| error.to_string())?;
        (backend.pid(), backend.image_name().to_owned())
    };
    let consent = consent_for(&app)?;
    let watcher =
        compuse_macos::AppWatcher::start(pid, consent, compuse_macos::WatchTiming::default(), out)
            .map_err(|error| error.to_string())?;
    Ok(Box::new(move || watcher.stop()))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn start(delay: u64, out: Sender<Observation>) -> Result<Stopper, String> {
    let _ = (
        delay,
        out,
        consent_for as fn(&str) -> Result<Consent, String>,
    );
    Err("watching needs Windows or macOS".to_owned())
}

fn utc_offset(arguments: &Arguments) -> Result<i32, String> {
    arguments.value("utc-offset").map_or(Ok(0), |value| {
        value
            .parse::<i32>()
            .ok()
            .filter(|minutes| minutes.abs() <= 14 * 60)
            .ok_or_else(|| {
                "--utc-offset must be minutes east of UTC, for example 330 or -300".to_owned()
            })
    })
}

fn outbox(arguments: &Arguments) -> Result<Option<Outbox<Stdio>>, String> {
    let Some(tool) = arguments.value("outbox-tool") else {
        return Ok(None);
    };
    let (server, client) = crate::companion::connect(arguments, 1)?;
    let destination = Destination {
        tool: tool.to_owned(),
        title_field: arguments.value("outbox-title").map(str::to_owned),
        body_field: arguments.value("outbox-body").unwrap_or("body").to_owned(),
        fixed: Map::new(),
    };
    let outbox = Outbox::open(
        client,
        destination,
        crate::companion::policy(arguments, &server),
    )?;
    eprintln!("Writing nudges to {server}.{tool}.");
    Ok(Some(outbox))
}

fn deliver(outbox: &mut Outbox<Stdio>, batch: &[Intervention]) {
    let Some(digest) = Digest::from_interventions("compuse", batch) else {
        return;
    };
    match outbox.deliver(&digest, &mut |reason| {
        ask(&format!("Write the nudges there? {reason}."))
    }) {
        Delivery::Delivered(_) => eprintln!("Wrote {} nudge(s) to the outbox.", digest.items.len()),
        Delivery::Unchanged => {}
        Delivery::Declined(_) => eprintln!("Not written to the outbox."),
        Delivery::Refused(reason) | Delivery::Failed(reason) => {
            eprintln!("Outbox: {}", printable(&reason));
        }
    }
}

pub fn watch(arguments: &Arguments) -> Result<(), String> {
    let minutes = arguments.number("minutes")?.unwrap_or(60);
    let delay = arguments.number("delay")?.unwrap_or(3);
    let clock = Clock {
        utc_offset_minutes: utc_offset(arguments)?,
        ..Clock::default()
    };
    let (out, observations) = mpsc::channel();
    let stopper = start(delay, out)?;
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopped);
    ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))
        .map_err(|error| format!("could not install the Ctrl+C handler: {error}"))?;
    eprintln!("Watching for {minutes} min; press Ctrl+C to stop.");
    let until = Instant::now() + Duration::from_secs(minutes * 60);
    let keep_going = || !stopped.load(Ordering::SeqCst) && Instant::now() < until;
    let mut companion = Companion::new(clock, AttentionPolicy::default());
    let mut outbox = outbox(arguments)?;
    let stats = follow(
        &observations,
        &mut companion,
        &keep_going,
        &now_ms,
        &mut |batch| {
            for intervention in batch {
                println!("{}", render(intervention));
            }
            if let Some(outbox) = outbox.as_mut() {
                deliver(outbox, batch);
            }
        },
    );
    let capture = stopper();
    eprintln!(
        "Stopped. {} new line(s), {} item(s), {} nudge(s); {} read(s), {} refused, {} password field(s) skipped.",
        stats.observations,
        stats.items,
        stats.interventions,
        capture.reads,
        capture.reads_refused,
        capture.capture.password_lines_dropped
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use compuse_companion::{AttentionPolicy, Author, Clock, Companion, Observation, SourceKind};

    use super::{follow, render};

    #[test]
    fn followed_observations_become_items_and_nudges() {
        let (out, observations) = mpsc::channel();
        out.send(Observation::new(
            1_796_029_200_000,
            SourceKind::Screen,
            "slack.exe",
            "dm-priya",
            Author::Unknown,
            "Security alert: new sign-in to your account from Lisbon",
        ))
        .unwrap();
        drop(out);
        let mut companion = Companion::new(Clock::default(), AttentionPolicy::default());
        let mut shown = Vec::new();
        let stats = follow(
            &observations,
            &mut companion,
            &|| true,
            &|| 1_796_029_201_000,
            &mut |batch| shown.extend(batch.iter().map(render)),
        );
        assert_eq!(stats.observations, 1);
        assert_eq!(stats.items, 1);
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert!(shown[0].starts_with("[now] "), "{}", shown[0]);
    }
}
