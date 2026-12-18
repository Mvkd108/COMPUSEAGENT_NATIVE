pub mod mapping;

#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
pub mod capture;
#[cfg(target_os = "macos")]
pub mod handoff;
#[cfg(target_os = "macos")]
pub mod keychain;
#[cfg(target_os = "macos")]
pub mod mic;
#[cfg(target_os = "macos")]
mod orb;
#[cfg(target_os = "macos")]
pub mod panel;
#[cfg(target_os = "macos")]
pub mod stt;
#[cfg(target_os = "macos")]
pub mod tts;
#[cfg(target_os = "macos")]
mod watch;

#[cfg(target_os = "macos")]
pub use ax::{AttachError, MacBackend};
#[cfg(target_os = "macos")]
pub use watch::{AppWatcher, WatchTiming};
