use std::fmt;

use crate::UtcInstant;
use crate::text::{
    ARTIFACT_REFERENCE_MAX_LENGTH, MESSAGE_MAX_LENGTH, is_valid_code, is_valid_text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerificationEvidenceKind {
    OsApiReturn,
    ExternalSideEffectObservation,
    DiagnosticArtifact,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VerificationEvidence {
    kind: VerificationEvidenceKind,
    code: String,
    description: String,
    observed_at: UtcInstant,
    artifact_reference: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceError {
    InvalidCode,
    InvalidDescription,
    InvalidArtifactReference,
}

impl VerificationEvidence {
    pub fn new(
        kind: VerificationEvidenceKind,
        code: impl Into<String>,
        description: impl Into<String>,
        observed_at: UtcInstant,
        artifact_reference: Option<String>,
    ) -> Result<Self, EvidenceError> {
        let code = code.into();
        let description = description.into();
        if !is_valid_code(&code) {
            return Err(EvidenceError::InvalidCode);
        }
        if !is_valid_text(&description, MESSAGE_MAX_LENGTH) {
            return Err(EvidenceError::InvalidDescription);
        }
        if artifact_reference
            .as_deref()
            .is_some_and(|reference| !is_valid_text(reference, ARTIFACT_REFERENCE_MAX_LENGTH))
        {
            return Err(EvidenceError::InvalidArtifactReference);
        }
        Ok(Self {
            kind,
            code,
            description,
            observed_at,
            artifact_reference,
        })
    }

    pub fn kind(&self) -> VerificationEvidenceKind {
        self.kind
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn observed_at(&self) -> UtcInstant {
        self.observed_at
    }

    pub fn artifact_reference(&self) -> Option<&str> {
        self.artifact_reference.as_deref()
    }
}

impl fmt::Display for EvidenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidCode => "the evidence code is not a valid contract code",
            Self::InvalidDescription => "the evidence description is not a valid contract message",
            Self::InvalidArtifactReference => {
                "an artifact reference must be 1 to 2048 UTF-16 code units and not whitespace-only"
            }
        })
    }
}

impl std::error::Error for EvidenceError {}
