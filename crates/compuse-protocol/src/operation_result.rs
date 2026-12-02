use compuse_contracts::{
    EvidenceError, FailureInfo, InfoError, OperationOutcome, OperationResult, RefusalInfo,
    VerificationEvidence, VerificationEvidenceKind,
};

use crate::timestamp::{instant_from_proto, instant_to_proto, parse_correlation_id};
use crate::v1::{self, operation_result_envelope::Detail};
use crate::{ProtocolError, ProtocolErrorCode};

pub fn operation_result_to_proto(result: &OperationResult) -> v1::OperationResultEnvelope {
    let refusal = result.refusal().map(|refusal| {
        Detail::Refusal(v1::RefusalInfo {
            code: refusal.code().to_owned(),
            message: refusal.message().to_owned(),
        })
    });
    let failure = result.failure().map(|failure| {
        Detail::Failure(v1::FailureInfo {
            code: failure.code().to_owned(),
            message: failure.message().to_owned(),
            is_transient: failure.is_transient(),
        })
    });
    v1::OperationResultEnvelope {
        correlation_id: result.correlation_id().to_string(),
        outcome: outcome_to_proto(result.outcome()) as i32,
        detail: refusal.or(failure),
        evidence: result.evidence().iter().map(evidence_to_proto).collect(),
    }
}

pub fn operation_result_from_proto(
    message: &v1::OperationResultEnvelope,
) -> Result<OperationResult, ProtocolError> {
    let correlation_id = parse_correlation_id(&message.correlation_id)?;
    let outcome = outcome_from_proto(message.outcome)?;
    let detail_matches = matches!(
        (outcome, &message.detail),
        (
            OperationOutcome::Committed | OperationOutcome::Indeterminate,
            None
        ) | (OperationOutcome::Refused, Some(Detail::Refusal(_)))
            | (OperationOutcome::Failed, Some(Detail::Failure(_)))
    );
    if !detail_matches {
        return Err(ProtocolError::new(
            ProtocolErrorCode::OutcomeDetailMismatch,
            "detail",
            "The outcome detail case does not match the operation outcome.",
        ));
    }
    let evidence = message
        .evidence
        .iter()
        .enumerate()
        .map(|(index, item)| evidence_from_proto(item, index))
        .collect::<Result<Vec<_>, _>>()?;
    match (outcome, &message.detail) {
        (OperationOutcome::Committed, _) => OperationResult::committed(correlation_id, evidence)
            .map_err(|_| {
                ProtocolError::new(
                    ProtocolErrorCode::MissingCommitmentEvidence,
                    "evidence",
                    "A committed result requires at least one external side-effect observation.",
                )
            }),
        (OperationOutcome::Refused, Some(Detail::Refusal(refusal))) => {
            let refusal = RefusalInfo::new(refusal.code.as_str(), refusal.message.as_str())
                .map_err(|error| info_error(error, ProtocolErrorCode::InvalidRefusal, "refusal"))?;
            Ok(OperationResult::refused(correlation_id, refusal, evidence))
        }
        (OperationOutcome::Failed, Some(Detail::Failure(failure))) => {
            let failure = FailureInfo::new(
                failure.code.as_str(),
                failure.message.as_str(),
                failure.is_transient,
            )
            .map_err(|error| info_error(error, ProtocolErrorCode::InvalidFailure, "failure"))?;
            Ok(OperationResult::failed(correlation_id, failure, evidence))
        }
        _ => Ok(OperationResult::indeterminate(correlation_id, evidence)),
    }
}

fn info_error(error: InfoError, code: ProtocolErrorCode, field: &str) -> ProtocolError {
    match error {
        InfoError::InvalidCode => ProtocolError::new(
            code,
            format!("{field}.code"),
            if field == "refusal" {
                "The refusal code is not a valid contract code."
            } else {
                "The failure code is not a valid contract code."
            },
        ),
        InfoError::InvalidMessage => ProtocolError::new(
            code,
            format!("{field}.message"),
            if field == "refusal" {
                "The refusal message is not a valid contract message."
            } else {
                "The failure message is not a valid contract message."
            },
        ),
    }
}

fn outcome_to_proto(outcome: OperationOutcome) -> v1::OperationOutcome {
    match outcome {
        OperationOutcome::Committed => v1::OperationOutcome::Committed,
        OperationOutcome::Refused => v1::OperationOutcome::Refused,
        OperationOutcome::Failed => v1::OperationOutcome::Failed,
        OperationOutcome::Indeterminate => v1::OperationOutcome::Indeterminate,
    }
}

fn outcome_from_proto(value: i32) -> Result<OperationOutcome, ProtocolError> {
    match v1::OperationOutcome::try_from(value) {
        Ok(v1::OperationOutcome::Committed) => Ok(OperationOutcome::Committed),
        Ok(v1::OperationOutcome::Refused) => Ok(OperationOutcome::Refused),
        Ok(v1::OperationOutcome::Failed) => Ok(OperationOutcome::Failed),
        Ok(v1::OperationOutcome::Indeterminate) => Ok(OperationOutcome::Indeterminate),
        Ok(v1::OperationOutcome::Unspecified) | Err(_) => Err(ProtocolError::new(
            ProtocolErrorCode::UnsupportedOutcome,
            "outcome",
            "The operation outcome is not a supported semantic value.",
        )),
    }
}

fn evidence_to_proto(evidence: &VerificationEvidence) -> v1::VerificationEvidence {
    v1::VerificationEvidence {
        kind: kind_to_proto(evidence.kind()) as i32,
        code: evidence.code().to_owned(),
        description: evidence.description().to_owned(),
        observed_at: Some(instant_to_proto(evidence.observed_at())),
        artifact_reference: evidence.artifact_reference().map(str::to_owned),
    }
}

fn evidence_from_proto(
    evidence: &v1::VerificationEvidence,
    index: usize,
) -> Result<VerificationEvidence, ProtocolError> {
    let kind = kind_from_proto(evidence.kind).ok_or_else(|| {
        ProtocolError::new(
            ProtocolErrorCode::InvalidEvidence,
            format!("evidence[{index}].kind"),
            "The evidence kind is not a supported semantic value.",
        )
    })?;
    let observed_at = evidence
        .observed_at
        .as_ref()
        .and_then(instant_from_proto)
        .ok_or_else(|| {
            ProtocolError::new(
                ProtocolErrorCode::InvalidTimestamp,
                format!("evidence[{index}].observed_at"),
                "The evidence timestamp is missing or not exactly representable.",
            )
        })?;
    VerificationEvidence::new(
        kind,
        evidence.code.as_str(),
        evidence.description.as_str(),
        observed_at,
        evidence.artifact_reference.clone(),
    )
    .map_err(|error| {
        let (field, message) = match error {
            EvidenceError::InvalidCode => {
                ("code", "The evidence code is not a valid contract code.")
            }
            EvidenceError::InvalidDescription => (
                "description",
                "The evidence description is not a valid contract message.",
            ),
            EvidenceError::InvalidArtifactReference => (
                "artifact_reference",
                "The artifact reference is not a valid contract value.",
            ),
        };
        ProtocolError::new(
            ProtocolErrorCode::InvalidEvidence,
            format!("evidence[{index}].{field}"),
            message,
        )
    })
}

fn kind_to_proto(kind: VerificationEvidenceKind) -> v1::VerificationEvidenceKind {
    match kind {
        VerificationEvidenceKind::OsApiReturn => v1::VerificationEvidenceKind::OsApiReturn,
        VerificationEvidenceKind::ExternalSideEffectObservation => {
            v1::VerificationEvidenceKind::ExternalSideEffectObservation
        }
        VerificationEvidenceKind::DiagnosticArtifact => {
            v1::VerificationEvidenceKind::DiagnosticArtifact
        }
    }
}

fn kind_from_proto(value: i32) -> Option<VerificationEvidenceKind> {
    match v1::VerificationEvidenceKind::try_from(value).ok()? {
        v1::VerificationEvidenceKind::OsApiReturn => Some(VerificationEvidenceKind::OsApiReturn),
        v1::VerificationEvidenceKind::ExternalSideEffectObservation => {
            Some(VerificationEvidenceKind::ExternalSideEffectObservation)
        }
        v1::VerificationEvidenceKind::DiagnosticArtifact => {
            Some(VerificationEvidenceKind::DiagnosticArtifact)
        }
        v1::VerificationEvidenceKind::Unspecified => None,
    }
}
