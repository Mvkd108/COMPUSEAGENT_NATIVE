pub mod mapping;

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
pub mod keychain;
#[cfg(target_os = "macos")]
mod watch;

#[cfg(target_os = "macos")]
pub use ax::{AttachError, MacBackend};
#[cfg(target_os = "macos")]
pub use watch::{AppWatcher, WatchTiming};
