use std::fmt;
use std::str::FromStr;

use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CorrelationId(Uuid);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CorrelationIdError {
    NotCanonical,
    Empty,
}

impl CorrelationId {
    pub fn generate() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(value: Uuid) -> Result<Self, CorrelationIdError> {
        if value.is_nil() {
            Err(CorrelationIdError::Empty)
        } else {
            Ok(Self(value))
        }
    }

    pub fn parse(value: &str) -> Result<Self, CorrelationIdError> {
        if !is_hyphenated_form(value) {
            return Err(CorrelationIdError::NotCanonical);
        }
        let parsed = Uuid::parse_str(value).map_err(|_| CorrelationIdError::NotCanonical)?;
        Self::from_uuid(parsed)
    }

    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

fn is_hyphenated_form(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

impl fmt::Display for CorrelationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0.hyphenated(), formatter)
    }
}

impl FromStr for CorrelationId {
    type Err = CorrelationIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for CorrelationIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotCanonical => {
                "a correlation identifier must use the 36-character hyphenated GUID form"
            }
            Self::Empty => "a correlation identifier cannot be the nil GUID",
        })
    }
}

impl std::error::Error for CorrelationIdError {}
