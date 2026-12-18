use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use compuse_agent::Backend;
use compuse_observer::{
    Consent, FrameSource, Header, Line, Observation, Pump, PumpStats, Signal, lines_from_snapshot,
};

use crate::backend::{AttachError, LinuxBackend, LinuxWindowTarget};

const POLL_INTERVAL_MS: u64 = 350;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchTiming {
    pub quiet_ms: u64,
    pub max_wait_ms: u64,
}

impl Default for WatchTiming {
    fn default() -> Self {
        Self {
            quiet_ms: 400,
            max_wait_ms: 3000,
        }
    }
}

struct WindowSource {
    backend: LinuxBackend,
}

impl FrameSource for WindowSource {
    fn header(&mut self) -> Option<Header> {
        let title = self.backend.target().title().to_owned();
        let app = self.backend.target().image_name().to_owned();
        Some(Header {
            app,
            container: title.clone(),
            window_title: title,
            excluded_from_capture: false,
        })
    }

    fn lines(&mut self) -> Option<Vec<Line>> {
        self.backend
            .snapshot()
            .ok()
            .map(|snapshot| lines_from_snapshot(&snapshot))
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

pub struct WindowWatcher {
    signals: Sender<Signal>,
    stop: Arc<AtomicBool>,
    ticker: Option<JoinHandle<()>>,
    pump: Option<JoinHandle<PumpStats>>,
}

impl WindowWatcher {
    pub fn start(
        target: LinuxWindowTarget,
        consent: Consent,
        timing: WatchTiming,
        out: Sender<Observation>,
    ) -> Result<Self, AttachError> {
        let (signals, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (pump_ready, pump_started) = mpsc::channel();
        let pump = std::thread::Builder::new()
            .name("compuse-linux-pump".to_owned())
            .spawn(move || {
                let backend = match LinuxBackend::attach(target) {
                    Ok(backend) => backend,
                    Err(error) => {
                        let _ = pump_ready.send(Err(error));
                        return PumpStats::default();
                    }
                };
                let _ = pump_ready.send(Ok(()));
                let mut pump = Pump::new(consent, timing.quiet_ms, timing.max_wait_ms);
                let mut source = WindowSource { backend };
                compuse_observer::run(&mut pump, &mut source, &receiver, &out, &now_ms)
            })
            .map_err(|_| AttachError::NoActiveWindow)?;
        if let Err(error) = pump_started
            .recv()
            .unwrap_or(Err(AttachError::NoActiveWindow))
        {
            let _ = pump.join();
            return Err(error);
        }
        let tick_signals = signals.clone();
        let tick_stop = Arc::clone(&stop);
        let ticker = std::thread::Builder::new()
            .name("compuse-linux-watch-tick".to_owned())
            .spawn(move || {
                while !tick_stop.load(Ordering::Acquire) {
                    if tick_signals.send(Signal::Changed).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(POLL_INTERVAL_MS));
                }
            })
            .map_err(|_| AttachError::NoActiveWindow)?;
        Ok(Self {
            signals,
            stop,
            ticker: Some(ticker),
            pump: Some(pump),
        })
    }

    pub fn pause(&self) {
        let _ = self.signals.send(Signal::Pause);
    }

    pub fn resume(&self) {
        let _ = self.signals.send(Signal::Resume);
    }

    pub fn stop(mut self) -> PumpStats {
        self.finish()
    }

    fn finish(&mut self) -> PumpStats {
        self.stop.store(true, Ordering::Release);
        let _ = self.signals.send(Signal::Stop);
        if let Some(ticker) = self.ticker.take() {
            let _ = ticker.join();
        }
        self.pump
            .take()
            .and_then(|pump| pump.join().ok())
            .unwrap_or_default()
    }
}

impl Drop for WindowWatcher {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_timing_matches_cross_platform_budget() {
        let timing = WatchTiming::default();
        assert_eq!(timing.quiet_ms, 400);
        assert_eq!(timing.max_wait_ms, 3000);
    }
}
