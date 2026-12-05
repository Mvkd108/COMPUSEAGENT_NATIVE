pub mod mapping;

#[cfg(target_os = "linux")]
mod bus;

#[cfg(target_os = "linux")]
pub use bus::{AtspiBackend, AttachError, applications};
