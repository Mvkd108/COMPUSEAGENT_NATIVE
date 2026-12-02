use compuse_contracts::{
    CommitError, CorrelationId, FailureInfo, OperationOutcome, OperationResult, RefusalInfo,
    UtcInstant, VerificationEvidence, VerificationEvidenceKind,
};

fn id() -> CorrelationId {
    CorrelationId::parse("abcdef01-2345-6789-abcd-ef0123456789").unwrap()
}

fn evidence(kind: VerificationEvidenceKind) -> VerificationEvidence {
    VerificationEvidence::new(
        kind,
        "observed",
        "Observed.",
        UtcInstant::from_unix(0, 0).unwrap(),
        None,
    )
    .unwrap()
}

#[test]
fn committed_requires_an_external_side_effect_observation() {
    assert_eq!(
        OperationResult::committed(id(), vec![]),
        Err(CommitError::NoEvidence)
    );
    assert_eq!(
        OperationResult::committed(id(), vec![evidence(VerificationEvidenceKind::OsApiReturn)]),
        Err(CommitError::NoExternalSideEffectObservation)
    );
    assert_eq!(
        OperationResult::committed(
            id(),
            vec![
                evidence(VerificationEvidenceKind::OsApiReturn),
                evidence(VerificationEvidenceKind::DiagnosticArtifact)
            ]
        ),
        Err(CommitError::NoExternalSideEffectObservation)
    );
    let committed = OperationResult::committed(
        id(),
        vec![
            evidence(VerificationEvidenceKind::OsApiReturn),
            evidence(VerificationEvidenceKind::ExternalSideEffectObservation),
        ],
    )
    .unwrap();
    assert_eq!(committed.outcome(), OperationOutcome::Committed);
    assert_eq!(committed.evidence().len(), 2);
    assert_eq!(
        committed.evidence()[0].kind(),
        VerificationEvidenceKind::OsApiReturn
    );
    assert!(committed.refusal().is_none() && committed.failure().is_none());
}

#[test]
fn refused_carries_refusal_only() {
    let refusal = RefusalInfo::new("policy_denied", "Not attempted.").unwrap();
    let result = OperationResult::refused(id(), refusal.clone(), vec![]);
    assert_eq!(result.outcome(), OperationOutcome::Refused);
    assert_eq!(result.refusal(), Some(&refusal));
    assert!(result.failure().is_none());
    assert!(result.evidence().is_empty());
}

#[test]
fn failed_carries_failure_only() {
    let failure = FailureInfo::new("timeout_expired", "Timed out.", true).unwrap();
    let result = OperationResult::failed(
        id(),
        failure.clone(),
        vec![evidence(VerificationEvidenceKind::DiagnosticArtifact)],
    );
    assert_eq!(result.outcome(), OperationOutcome::Failed);
    assert_eq!(result.failure(), Some(&failure));
    assert!(result.refusal().is_none());
    assert_eq!(result.evidence().len(), 1);
}

#[test]
fn indeterminate_allows_empty_evidence() {
    let result = OperationResult::indeterminate(id(), vec![]);
    assert_eq!(result.outcome(), OperationOutcome::Indeterminate);
    assert_eq!(result.correlation_id(), id());
    assert!(
        result.refusal().is_none() && result.failure().is_none() && result.evidence().is_empty()
    );
}

#[test]
fn outcome_tokens_are_exact_lowercase_words() {
    let tokens: Vec<_> = OperationOutcome::ALL
        .iter()
        .map(|outcome| outcome.token())
        .collect();
    assert_eq!(tokens, ["committed", "refused", "failed", "indeterminate"]);
    for outcome in OperationOutcome::ALL {
        assert_eq!(outcome.token().parse::<OperationOutcome>(), Ok(outcome));
        assert_eq!(outcome.to_string(), outcome.token());
    }
    for token in [
        "Committed",
        "COMMITTED",
        " committed",
        "committed ",
        "success",
        "",
        "1",
    ] {
        assert!(token.parse::<OperationOutcome>().is_err(), "{token:?}");
    }
}
