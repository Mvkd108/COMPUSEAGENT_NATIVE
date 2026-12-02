use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperationOutcome {
    Committed,
    Refused,
    Failed,
    Indeterminate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownOutcomeToken;

impl OperationOutcome {
    pub const ALL: [Self; 4] = [
        Self::Committed,
        Self::Refused,
        Self::Failed,
        Self::Indeterminate,
    ];

    pub fn token(self) -> &'static str {
        match self {
            Self::Committed => "committed",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::Indeterminate => "indeterminate",
        }
    }
}

impl fmt::Display for OperationOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.token())
    }
}

impl FromStr for OperationOutcome {
    type Err = UnknownOutcomeToken;

    fn from_str(token: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|outcome| outcome.token() == token)
            .ok_or(UnknownOutcomeToken)
    }
}

impl fmt::Display for UnknownOutcomeToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "an outcome token must be exactly committed, refused, failed, or indeterminate",
        )
    }
}

impl std::error::Error for UnknownOutcomeToken {}
