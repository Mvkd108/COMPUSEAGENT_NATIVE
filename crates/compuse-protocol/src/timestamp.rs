use compuse_contracts::{CorrelationId, UtcInstant};
use prost_types::Timestamp;

use crate::{ProtocolError, ProtocolErrorCode};

pub(crate) fn instant_to_proto(instant: UtcInstant) -> Timestamp {
    Timestamp {
        seconds: instant.unix_seconds(),
        nanos: instant.unix_nanos(),
    }
}

pub(crate) fn instant_from_proto(timestamp: &Timestamp) -> Option<UtcInstant> {
    UtcInstant::from_unix(timestamp.seconds, timestamp.nanos).ok()
}

pub(crate) fn parse_correlation_id(value: &str) -> Result<CorrelationId, ProtocolError> {
    CorrelationId::parse(value)
        .ok()
        .filter(|parsed| parsed.to_string() == value)
        .ok_or_else(|| {
            ProtocolError::new(
                ProtocolErrorCode::InvalidCorrelationId,
                "correlation_id",
                "The correlation identifier is not canonical.",
            )
        })
}
