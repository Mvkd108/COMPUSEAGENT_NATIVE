use std::fmt;

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum McpError {
    Io(String),
    Closed,
    Timeout,
    TooLarge,
    Protocol(String),
    Rpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },
    NoCommonVersion(Vec<String>),
}

impl fmt::Display for McpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(reason) => write!(f, "transport error: {reason}"),
            Self::Closed => write!(f, "the server closed the connection"),
            Self::Timeout => write!(f, "the server did not answer in time"),
            Self::TooLarge => write!(f, "the server sent a message over the size limit"),
            Self::Protocol(reason) => write!(f, "protocol error: {reason}"),
            Self::Rpc { code, message, .. } => write!(f, "server error {code}: {message}"),
            Self::NoCommonVersion(supported) => write!(
                f,
                "no common protocol version; the server supports {}",
                supported.join(", ")
            ),
        }
    }
}

impl std::error::Error for McpError {}
