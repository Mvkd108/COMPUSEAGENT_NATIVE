use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProtocolErrorCode {
    UnsupportedOutcome = 1,
    InvalidCorrelationId = 2,
    OutcomeDetailMismatch = 3,
    InvalidRefusal = 4,
    InvalidFailure = 5,
    InvalidEvidence = 6,
    InvalidTimestamp = 7,
    MissingCommitmentEvidence = 8,
    UnsupportedTransferEffect = 9,
    InvalidSource = 10,
    InvalidTarget = 11,
    InvalidDeadline = 12,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    code: ProtocolErrorCode,
    field_path: String,
    message: &'static str,
}

impl ProtocolError {
    pub(crate) fn new(
        code: ProtocolErrorCode,
        field_path: impl Into<String>,
        message: &'static str,
    ) -> Self {
        Self {
            code,
            field_path: field_path.into(),
            message,
        }
    }

    pub fn code(&self) -> ProtocolErrorCode {
        self.code
    }

    pub fn field_path(&self) -> &str {
        &self.field_path
    }

    pub fn message(&self) -> &'static str {
        self.message
    }
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:?} at {}: {}",
            self.code, self.field_path, self.message
        )
    }
}

impl std::error::Error for ProtocolError {}
