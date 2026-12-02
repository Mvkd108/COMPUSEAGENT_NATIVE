use std::fmt;

use crate::{
    CorrelationId, FailureInfo, OperationOutcome, RefusalInfo, VerificationEvidence,
    VerificationEvidenceKind,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationResult {
    correlation_id: CorrelationId,
    detail: Detail,
    evidence: Vec<VerificationEvidence>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Detail {
    Committed,
    Refused(RefusalInfo),
    Failed(FailureInfo),
    Indeterminate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitError {
    NoEvidence,
    NoExternalSideEffectObservation,
}

impl OperationResult {
    pub fn committed(
        correlation_id: CorrelationId,
        evidence: Vec<VerificationEvidence>,
    ) -> Result<Self, CommitError> {
        if evidence.is_empty() {
            return Err(CommitError::NoEvidence);
        }
        if !evidence
            .iter()
            .any(|item| item.kind() == VerificationEvidenceKind::ExternalSideEffectObservation)
        {
            return Err(CommitError::NoExternalSideEffectObservation);
        }
        Ok(Self {
            correlation_id,
            detail: Detail::Committed,
            evidence,
        })
    }

    pub fn refused(
        correlation_id: CorrelationId,
        refusal: RefusalInfo,
        evidence: Vec<VerificationEvidence>,
    ) -> Self {
        Self {
            correlation_id,
            detail: Detail::Refused(refusal),
            evidence,
        }
    }

    pub fn failed(
        correlation_id: CorrelationId,
        failure: FailureInfo,
        evidence: Vec<VerificationEvidence>,
    ) -> Self {
        Self {
            correlation_id,
            detail: Detail::Failed(failure),
            evidence,
        }
    }

    pub fn indeterminate(
        correlation_id: CorrelationId,
        evidence: Vec<VerificationEvidence>,
    ) -> Self {
        Self {
            correlation_id,
            detail: Detail::Indeterminate,
            evidence,
        }
    }

    pub fn correlation_id(&self) -> CorrelationId {
        self.correlation_id
    }

    pub fn outcome(&self) -> OperationOutcome {
        match self.detail {
            Detail::Committed => OperationOutcome::Committed,
            Detail::Refused(_) => OperationOutcome::Refused,
            Detail::Failed(_) => OperationOutcome::Failed,
            Detail::Indeterminate => OperationOutcome::Indeterminate,
        }
    }

    pub fn refusal(&self) -> Option<&RefusalInfo> {
        match &self.detail {
            Detail::Refused(refusal) => Some(refusal),
            _ => None,
        }
    }

    pub fn failure(&self) -> Option<&FailureInfo> {
        match &self.detail {
            Detail::Failed(failure) => Some(failure),
            _ => None,
        }
    }

    pub fn evidence(&self) -> &[VerificationEvidence] {
        &self.evidence
    }
}

impl fmt::Display for CommitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NoEvidence => "a committed result requires non-empty evidence",
            Self::NoExternalSideEffectObservation => {
                "a committed result requires at least one external side-effect observation; an OS or API return is not proof"
            }
        })
    }
}

impl std::error::Error for CommitError {}
