#[cfg(windows)]
fn main() {
    use std::time::{Duration, Instant};

    use compuse_agent::{Backend, ObservationBudget, Snapshot, SnapshotId};
    use compuse_windows::{WindowTarget, WindowsBackend};

    let mut arguments = std::env::args().skip(1);
    let delay: u64 = arguments
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3);
    let repeat: usize = arguments
        .next()
        .and_then(|value| value.parse().ok())
        .unwrap_or(10)
        .max(1);
    eprintln!(
        "Focus the window to observe. Capturing in {delay} s, then {repeat} timed snapshots."
    );
    std::thread::sleep(Duration::from_secs(delay));
    let target = match WindowTarget::foreground() {
        Ok(target) => target,
        Err(error) => {
            eprintln!("No usable foreground window: {error}");
            std::process::exit(1);
        }
    };
    let mut backend = match WindowsBackend::attach(target) {
        Ok(backend) => backend,
        Err(error) => {
            eprintln!("Could not attach: {error}");
            std::process::exit(1);
        }
    };
    let mut timings = Vec::with_capacity(repeat);
    let mut last = None;
    for _ in 0..repeat {
        let clock = Instant::now();
        let raw = backend.snapshot();
        timings.push(clock.elapsed());
        last = Some(raw);
    }
    let raw = match last {
        Some(Ok(raw)) => raw,
        _ => {
            eprintln!("Snapshot failed.");
            std::process::exit(1);
        }
    };
    let raw_count = raw.elements.len();
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    let rendered = snapshot.render();
    print!("{rendered}");
    timings.sort_unstable();
    let percentile = |fraction: f64| {
        timings[((timings.len() - 1) as f64 * fraction).round() as usize].as_secs_f64() * 1000.0
    };
    eprintln!(
        "observe_ms p50={:.2} p95={:.2} max={:.2} runs={} raw_elements={} observed={} dropped={} observation_bytes={}",
        percentile(0.5),
        percentile(0.95),
        percentile(1.0),
        timings.len(),
        raw_count,
        snapshot.elements().len(),
        snapshot.dropped(),
        rendered.len()
    );
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This example needs Windows.");
    std::process::exit(2);
}
