use compuse_contracts::{
    CorrelationId, FailureInfo, OperationOutcome, OperationResult, RefusalInfo, UtcInstant,
    VerificationEvidence, VerificationEvidenceKind,
};
use compuse_protocol::v1::{self, operation_result_envelope::Detail};
use compuse_protocol::{ProtocolErrorCode, operation_result_from_proto, operation_result_to_proto};

const CORRELATION: &str = "abcdef01-2345-6789-abcd-ef0123456789";

fn id() -> CorrelationId {
    CorrelationId::parse(CORRELATION).unwrap()
}

fn instant() -> UtcInstant {
    UtcInstant::from_unix(1_767_225_600, 123_456_700).unwrap()
}

fn evidence(
    kind: VerificationEvidenceKind,
    code: &str,
    artifact: Option<&str>,
) -> VerificationEvidence {
    VerificationEvidence::new(
        kind,
        code,
        "Observed.",
        instant(),
        artifact.map(str::to_owned),
    )
    .unwrap()
}

fn round_trip(result: &OperationResult) -> OperationResult {
    operation_result_from_proto(&operation_result_to_proto(result)).unwrap()
}

fn proto_evidence(kind: v1::VerificationEvidenceKind) -> v1::VerificationEvidence {
    v1::VerificationEvidence {
        kind: kind as i32,
        code: "drop_observed".to_owned(),
        description: "The drop completed.".to_owned(),
        observed_at: Some(prost_types::Timestamp {
            seconds: 1_767_225_600,
            nanos: 0,
        }),
        artifact_reference: None,
    }
}

fn observation() -> v1::VerificationEvidence {
    proto_evidence(v1::VerificationEvidenceKind::ExternalSideEffectObservation)
}

fn envelope(
    outcome: v1::OperationOutcome,
    detail: Option<Detail>,
    evidence: Vec<v1::VerificationEvidence>,
) -> v1::OperationResultEnvelope {
    v1::OperationResultEnvelope {
        correlation_id: CORRELATION.to_owned(),
        outcome: outcome as i32,
        detail,
        evidence,
    }
}

fn refusal(code: &str, message: &str) -> Detail {
    Detail::Refusal(v1::RefusalInfo {
        code: code.to_owned(),
        message: message.to_owned(),
    })
}

fn failure(code: &str, message: &str) -> Detail {
    Detail::Failure(v1::FailureInfo {
        code: code.to_owned(),
        message: message.to_owned(),
        is_transient: true,
    })
}

fn committed_with(evidence: Vec<v1::VerificationEvidence>) -> v1::OperationResultEnvelope {
    envelope(v1::OperationOutcome::Committed, None, evidence)
}

fn assert_rejected(
    message: &v1::OperationResultEnvelope,
    code: ProtocolErrorCode,
    field_path: &str,
) {
    let error = operation_result_from_proto(message).unwrap_err();
    assert_eq!(
        (error.code(), error.field_path()),
        (code, field_path),
        "{message:?}"
    );
}

#[test]
fn every_outcome_round_trips() {
    let committed = OperationResult::committed(
        id(),
        vec![
            evidence(
                VerificationEvidenceKind::ExternalSideEffectObservation,
                "drop_observed",
                None,
            ),
            evidence(
                VerificationEvidenceKind::DiagnosticArtifact,
                "trace_captured",
                Some("diag://trace"),
            ),
            evidence(VerificationEvidenceKind::OsApiReturn, "api_succeeded", None),
        ],
    )
    .unwrap();
    let refused = OperationResult::refused(
        id(),
        RefusalInfo::new("policy_denied", "Not attempted.").unwrap(),
        vec![],
    );
    let transient = OperationResult::failed(
        id(),
        FailureInfo::new("timeout_expired", "Timed out.", true).unwrap(),
        vec![],
    );
    let permanent = OperationResult::failed(
        id(),
        FailureInfo::new("access_denied", "Denied.", false).unwrap(),
        vec![evidence(
            VerificationEvidenceKind::DiagnosticArtifact,
            "second_diag",
            Some("diag://second"),
        )],
    );
    let indeterminate = OperationResult::indeterminate(id(), vec![]);
    for result in [committed, refused, transient, permanent, indeterminate] {
        assert_eq!(round_trip(&result), result);
    }
}

#[test]
fn correlation_is_emitted_lowercase_and_accepted_only_lowercase() {
    let result = OperationResult::indeterminate(
        CorrelationId::parse("ABCDEF01-2345-6789-ABCD-EF0123456789").unwrap(),
        vec![],
    );
    let message = operation_result_to_proto(&result);
    assert_eq!(message.correlation_id, CORRELATION);
    for value in [
        "ABCDEF01-2345-6789-ABCD-EF0123456789".to_owned(),
        format!(" {CORRELATION}"),
        format!("{CORRELATION} "),
        format!("\t{CORRELATION}"),
        String::new(),
        "{abcdef01-2345-6789-abcd-ef0123456789}".to_owned(),
        "(abcdef01-2345-6789-abcd-ef0123456789)".to_owned(),
        "abcdef0123456789abcdef0123456789".to_owned(),
        "not-a-guid".to_owned(),
        "00000000-0000-0000-0000-000000000000".to_owned(),
    ] {
        let mut message = envelope(v1::OperationOutcome::Indeterminate, None, vec![]);
        message.correlation_id = value;
        assert_rejected(
            &message,
            ProtocolErrorCode::InvalidCorrelationId,
            "correlation_id",
        );
    }
}

#[test]
fn unspecified_and_unknown_outcomes_are_rejected() {
    let mut message = envelope(v1::OperationOutcome::Unspecified, None, vec![]);
    assert_rejected(&message, ProtocolErrorCode::UnsupportedOutcome, "outcome");
    message.outcome = 99;
    assert_rejected(&message, ProtocolErrorCode::UnsupportedOutcome, "outcome");
}

#[test]
fn outcome_detail_mismatches_are_rejected() {
    let cases = [
        envelope(
            v1::OperationOutcome::Failed,
            Some(refusal("policy_denied", "No.")),
            vec![],
        ),
        envelope(
            v1::OperationOutcome::Refused,
            Some(failure("timeout_expired", "No.")),
            vec![],
        ),
        envelope(
            v1::OperationOutcome::Committed,
            Some(refusal("policy_denied", "No.")),
            vec![observation()],
        ),
        envelope(
            v1::OperationOutcome::Indeterminate,
            Some(failure("timeout_expired", "No.")),
            vec![],
        ),
        envelope(v1::OperationOutcome::Refused, None, vec![]),
        envelope(v1::OperationOutcome::Failed, None, vec![]),
    ];
    for message in &cases {
        assert_rejected(message, ProtocolErrorCode::OutcomeDetailMismatch, "detail");
    }
}

#[test]
fn invalid_refusal_and_failure_values_report_field_paths() {
    let long_code = "a".repeat(65);
    let long_message = "m".repeat(1025);
    for (code, message, path) in [
        ("", "Not attempted.", "refusal.code"),
        ("Policy_denied", "Not attempted.", "refusal.code"),
        ("policy-denied", "Not attempted.", "refusal.code"),
        ("policy_dénied", "Not attempted.", "refusal.code"),
        (long_code.as_str(), "Not attempted.", "refusal.code"),
        ("policy_denied", "", "refusal.message"),
        ("policy_denied", "   ", "refusal.message"),
        ("policy_denied", long_message.as_str(), "refusal.message"),
    ] {
        let message = envelope(
            v1::OperationOutcome::Refused,
            Some(refusal(code, message)),
            vec![],
        );
        assert_rejected(&message, ProtocolErrorCode::InvalidRefusal, path);
    }
    for (code, message, path) in [
        ("", "Failed.", "failure.code"),
        ("timeout_expired", "   ", "failure.message"),
    ] {
        let message = envelope(
            v1::OperationOutcome::Failed,
            Some(failure(code, message)),
            vec![],
        );
        assert_rejected(&message, ProtocolErrorCode::InvalidFailure, path);
    }
}

#[test]
fn invalid_evidence_reports_indexed_field_paths() {
    let mut unspecified = observation();
    unspecified.kind = v1::VerificationEvidenceKind::Unspecified as i32;
    let mut unknown = observation();
    unknown.kind = 99;
    let mut empty_code = observation();
    empty_code.code = String::new();
    let mut blank_description = observation();
    blank_description.description = "   ".to_owned();
    let artifact = |value: String| {
        let mut item = observation();
        item.artifact_reference = Some(value);
        item
    };
    let cases = [
        (unspecified, "evidence[1].kind"),
        (unknown, "evidence[1].kind"),
        (empty_code, "evidence[1].code"),
        (blank_description, "evidence[1].description"),
        (artifact(String::new()), "evidence[1].artifact_reference"),
        (artifact("   ".to_owned()), "evidence[1].artifact_reference"),
        (artifact("a".repeat(2049)), "evidence[1].artifact_reference"),
    ];
    for (item, path) in cases {
        assert_rejected(
            &committed_with(vec![observation(), item]),
            ProtocolErrorCode::InvalidEvidence,
            path,
        );
    }
}

#[test]
fn missing_out_of_range_and_sub_tick_timestamps_are_rejected() {
    let mut missing = observation();
    missing.observed_at = None;
    assert_rejected(
        &committed_with(vec![missing]),
        ProtocolErrorCode::InvalidTimestamp,
        "evidence[0].observed_at",
    );
    for (seconds, nanos) in [
        (-62_135_596_801, 0),
        (253_402_300_800, 0),
        (0, -1),
        (0, 1_000_000_000),
        (0, 50),
    ] {
        let mut item = observation();
        item.observed_at = Some(prost_types::Timestamp { seconds, nanos });
        assert_rejected(
            &committed_with(vec![item]),
            ProtocolErrorCode::InvalidTimestamp,
            "evidence[0].observed_at",
        );
    }
}

#[test]
fn committed_without_external_observation_is_rejected() {
    let os_api = proto_evidence(v1::VerificationEvidenceKind::OsApiReturn);
    let diagnostic = proto_evidence(v1::VerificationEvidenceKind::DiagnosticArtifact);
    for evidence in [
        vec![],
        vec![os_api.clone()],
        vec![diagnostic.clone()],
        vec![os_api, diagnostic],
    ] {
        assert_rejected(
            &committed_with(evidence),
            ProtocolErrorCode::MissingCommitmentEvidence,
            "evidence",
        );
    }
}

#[test]
fn evidence_is_validated_before_detail_values() {
    let mut bad = observation();
    bad.code = String::new();
    let message = envelope(
        v1::OperationOutcome::Refused,
        Some(refusal("", "")),
        vec![bad],
    );
    assert_rejected(
        &message,
        ProtocolErrorCode::InvalidEvidence,
        "evidence[0].code",
    );
}

#[test]
fn committed_outcome_survives_decoding() {
    let result = operation_result_from_proto(&committed_with(vec![observation()])).unwrap();
    assert_eq!(result.outcome(), OperationOutcome::Committed);
}

#[test]
fn error_codes_keep_their_numbers() {
    let codes = [
        (ProtocolErrorCode::UnsupportedOutcome, 1),
        (ProtocolErrorCode::InvalidCorrelationId, 2),
        (ProtocolErrorCode::OutcomeDetailMismatch, 3),
        (ProtocolErrorCode::InvalidRefusal, 4),
        (ProtocolErrorCode::InvalidFailure, 5),
        (ProtocolErrorCode::InvalidEvidence, 6),
        (ProtocolErrorCode::InvalidTimestamp, 7),
        (ProtocolErrorCode::MissingCommitmentEvidence, 8),
        (ProtocolErrorCode::UnsupportedTransferEffect, 9),
        (ProtocolErrorCode::InvalidSource, 10),
        (ProtocolErrorCode::InvalidTarget, 11),
        (ProtocolErrorCode::InvalidDeadline, 12),
    ];
    for (code, number) in codes {
        assert_eq!(code as i32, number);
    }
}
