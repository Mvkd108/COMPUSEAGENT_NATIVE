pub mod atspi;
pub mod backend;
pub mod capture;
pub mod desktop;
pub mod keyring;
pub mod mapping;

pub use backend::{AttachError, LinuxBackend, LinuxWindowTarget};
pub use capture::CapturedFrame;
pub use desktop::LinuxWindowInfo;
