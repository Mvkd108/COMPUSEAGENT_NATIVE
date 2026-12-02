use std::fmt;

use crate::text::{MESSAGE_MAX_LENGTH, is_valid_code, is_valid_text};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RefusalInfo {
    code: String,
    message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FailureInfo {
    code: String,
    message: String,
    is_transient: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfoError {
    InvalidCode,
    InvalidMessage,
}

fn validate(code: String, message: String) -> Result<(String, String), InfoError> {
    if !is_valid_code(&code) {
        return Err(InfoError::InvalidCode);
    }
    if !is_valid_text(&message, MESSAGE_MAX_LENGTH) {
        return Err(InfoError::InvalidMessage);
    }
    Ok((code, message))
}

impl RefusalInfo {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Result<Self, InfoError> {
        let (code, message) = validate(code.into(), message.into())?;
        Ok(Self { code, message })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl FailureInfo {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        is_transient: bool,
    ) -> Result<Self, InfoError> {
        let (code, message) = validate(code.into(), message.into())?;
        Ok(Self {
            code,
            message,
            is_transient,
        })
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn is_transient(&self) -> bool {
        self.is_transient
    }
}

impl fmt::Display for InfoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidCode => {
                "a contract code must be 1 to 64 ASCII characters, start with a-z, and contain only a-z, 0-9, or underscores"
            }
            Self::InvalidMessage => {
                "a contract message must be 1 to 1024 UTF-16 code units and not whitespace-only"
            }
        })
    }
}

impl std::error::Error for InfoError {}
