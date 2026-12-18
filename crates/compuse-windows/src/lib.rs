pub mod mapping;

#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod dpapi;
#[cfg(windows)]
pub mod handoff;
#[cfg(windows)]
pub mod hud;
#[cfg(windows)]
pub mod orb;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod panel;
#[cfg(windows)]
pub mod pill;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod tts;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
pub mod voice;
#[cfg(windows)]
pub mod voice_stream;
#[cfg(windows)]
mod watch;

#[cfg(windows)]
pub use uia::{AttachError, WindowTarget, WindowsBackend};
#[cfg(windows)]
pub use watch::{WatchTiming, WindowWatcher};
