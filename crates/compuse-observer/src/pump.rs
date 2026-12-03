use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use compuse_companion::Observation;

use crate::debounce::Debouncer;
use crate::observer::{CaptureStats, Consent, Line, Observer, TextFrame};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub app: String,
    pub window_title: String,
    pub container: String,
    pub excluded_from_capture: bool,
}

pub trait FrameSource {
    fn header(&mut self) -> Option<Header>;
    fn lines(&mut self) -> Option<Vec<Line>>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    Changed,
    Announcement(String),
    Pause,
    Resume,
    Stop,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PumpStats {
    pub signals: u64,
    pub reads: u64,
    pub reads_refused: u64,
    pub source_gone: u64,
    pub capture: CaptureStats,
}

#[derive(Debug)]
pub struct Pump {
    debouncer: Debouncer<()>,
    observer: Observer,
    stats: PumpStats,
}

const ANNOUNCEMENTS: &str = "announcements";

impl Pump {
    pub fn new(consent: Consent, quiet_ms: u64, max_wait_ms: u64) -> Self {
        Self {
            debouncer: Debouncer::new(quiet_ms, max_wait_ms),
            observer: Observer::new(consent),
            stats: PumpStats::default(),
        }
    }

    pub fn stats(&self) -> PumpStats {
        PumpStats {
            capture: self.observer.stats(),
            ..self.stats
        }
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.debouncer.next_deadline()
    }

    fn admitted<S: FrameSource>(&mut self, source: &mut S, at_ms: u64) -> Option<Header> {
        let Some(header) = source.header() else {
            self.stats.source_gone += 1;
            return None;
        };
        let probe = frame(at_ms, &header, &header.container, Vec::new());
        if self.observer.consent().allows(&probe) {
            Some(header)
        } else {
            self.stats.reads_refused += 1;
            None
        }
    }

    pub fn signal<S: FrameSource>(
        &mut self,
        signal: Signal,
        now_ms: u64,
        source: &mut S,
    ) -> Vec<Observation> {
        self.stats.signals += 1;
        match signal {
            Signal::Changed => {
                self.debouncer.mark((), now_ms);
                Vec::new()
            }
            Signal::Announcement(text) => {
                let Some(header) = self.admitted(source, now_ms) else {
                    return Vec::new();
                };
                let lines = vec![Line::plain(&text)];
                self.observer
                    .ingest(&frame(now_ms, &header, ANNOUNCEMENTS, lines))
            }
            Signal::Pause => {
                self.observer.consent_mut().pause();
                Vec::new()
            }
            Signal::Resume => {
                self.observer.consent_mut().resume();
                Vec::new()
            }
            Signal::Stop => Vec::new(),
        }
    }

    pub fn poll<S: FrameSource>(&mut self, now_ms: u64, source: &mut S) -> Vec<Observation> {
        if self.debouncer.due(now_ms).is_empty() {
            return Vec::new();
        }
        let Some(header) = self.admitted(source, now_ms) else {
            return Vec::new();
        };
        self.stats.reads += 1;
        let Some(lines) = source.lines() else {
            self.stats.source_gone += 1;
            return Vec::new();
        };
        let container = header.container.clone();
        self.observer
            .ingest(&frame(now_ms, &header, &container, lines))
    }
}

fn frame(at_ms: u64, header: &Header, container: &str, lines: Vec<Line>) -> TextFrame {
    TextFrame {
        at_ms,
        app: header.app.clone(),
        window_title: header.window_title.clone(),
        container: container.to_owned(),
        excluded_from_capture: header.excluded_from_capture,
        lines,
    }
}

pub fn run<S: FrameSource>(
    pump: &mut Pump,
    source: &mut S,
    signals: &Receiver<Signal>,
    out: &Sender<Observation>,
    now_ms: &dyn Fn() -> u64,
) -> PumpStats {
    loop {
        let wait = pump
            .next_deadline()
            .map_or(Duration::from_secs(3600), |deadline| {
                Duration::from_millis(deadline.saturating_sub(now_ms()))
            });
        let mut emitted = match signals.recv_timeout(wait) {
            Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(signal) => pump.signal(signal, now_ms(), source),
            Err(RecvTimeoutError::Timeout) => Vec::new(),
        };
        emitted.extend(pump.poll(now_ms(), source));
        for observation in emitted {
            if out.send(observation).is_err() {
                return pump.stats();
            }
        }
    }
    pump.stats()
}
