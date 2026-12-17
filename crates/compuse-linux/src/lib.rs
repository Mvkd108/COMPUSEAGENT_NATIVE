pub mod atspi;
pub mod audio;
pub mod backend;
pub mod capture;
pub mod desktop;
pub mod keyring;
pub mod mapping;
pub mod watch;

pub use backend::{AttachError, LinuxBackend, LinuxWindowTarget};
pub use capture::{CapturedFrame, CropMapping};
pub use desktop::LinuxWindowInfo;
pub use watch::{WatchTiming, WindowWatcher};
