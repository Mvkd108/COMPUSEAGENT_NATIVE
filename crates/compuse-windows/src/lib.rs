pub mod mapping;

#[cfg(windows)]
mod uia;

#[cfg(windows)]
pub use uia::{AttachError, WindowTarget, WindowsBackend};
