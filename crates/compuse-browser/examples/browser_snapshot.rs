use std::time::{Duration, Instant};

use compuse_agent::{Backend, ObservationBudget, Snapshot, SnapshotId};
use compuse_browser::BrowserBackend;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let endpoint = arguments
        .next()
        .unwrap_or_else(|| "http://127.0.0.1:9222".to_owned());
    let url = arguments.next();
    let mut backend = match BrowserBackend::connect(&endpoint, Duration::from_secs(10)) {
        Ok(backend) => backend,
        Err(error) => {
            eprintln!(
                "{error}. Start Chrome with --remote-debugging-port=9222 and a separate --user-data-dir."
            );
            std::process::exit(1);
        }
    };
    if let Some(url) = url
        && let Err(error) = backend.navigate(&url)
    {
        eprintln!("navigation failed: {error}");
        std::process::exit(1);
    }
    let mut timings = Vec::new();
    let mut last = None;
    for _ in 0..10 {
        let clock = Instant::now();
        last = Some(backend.snapshot());
        timings.push(clock.elapsed());
    }
    let raw = match last {
        Some(Ok(raw)) => raw,
        _ => {
            eprintln!("snapshot failed");
            std::process::exit(1);
        }
    };
    let snapshot = Snapshot::build(SnapshotId(1), raw, ObservationBudget::default());
    let rendered = snapshot.render();
    print!("{rendered}");
    timings.sort_unstable();
    eprintln!(
        "observe_ms p50={:.2} max={:.2} elements={} bytes={}",
        timings[timings.len() / 2].as_secs_f64() * 1000.0,
        timings[timings.len() - 1].as_secs_f64() * 1000.0,
        snapshot.elements().len(),
        rendered.len()
    );
}
