mod debounce;
mod observer;
mod pump;
mod snapshot;

pub use debounce::Debouncer;
pub use observer::{CaptureStats, Consent, Line, Observer, TextFrame};
pub use pump::{FrameSource, Header, Pump, PumpStats, Signal, run};
pub use snapshot::lines_from_snapshot;

pub use compuse_companion::Observation;
