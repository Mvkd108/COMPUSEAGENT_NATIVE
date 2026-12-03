mod client;
mod error;
mod gate;
mod host;
mod schema;
mod tool;
mod transport;

pub use client::{Client, Implementation, LATEST_VERSION, LEGACY_VERSIONS, Negotiated};
pub use error::McpError;
pub use gate::{Approved, Gate, Pending, Risk, RiskLevel, ToolPolicy, Verdict};
pub use host::{McpToolHost, signature};
pub use schema::{Validation, validate};
pub use tool::{Annotations, CallOutcome, Tool};
pub use transport::{Stdio, Transport};
