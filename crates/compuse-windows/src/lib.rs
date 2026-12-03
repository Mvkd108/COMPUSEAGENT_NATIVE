pub mod mapping;

#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod watch;

#[cfg(windows)]
pub use uia::{AttachError, WindowTarget, WindowsBackend};
#[cfg(windows)]
pub use watch::{WatchTiming, WindowWatcher};
