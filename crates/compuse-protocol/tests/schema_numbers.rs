mod hex;

use compuse_protocol::v1;
use prost::Message;

#[test]
fn enum_numbers_are_frozen() {
    let outcomes = [
        (v1::OperationOutcome::Unspecified, 0),
        (v1::OperationOutcome::Committed, 1),
        (v1::OperationOutcome::Refused, 2),
        (v1::OperationOutcome::Failed, 3),
        (v1::OperationOutcome::Indeterminate, 4),
    ];
    for (value, number) in outcomes {
        assert_eq!(value as i32, number);
    }
    let kinds = [
        (v1::VerificationEvidenceKind::Unspecified, 0),
        (v1::VerificationEvidenceKind::OsApiReturn, 1),
        (
            v1::VerificationEvidenceKind::ExternalSideEffectObservation,
            2,
        ),
        (v1::VerificationEvidenceKind::DiagnosticArtifact, 3),
    ];
    for (value, number) in kinds {
        assert_eq!(value as i32, number);
    }
    let effects = [
        (v1::TransferEffect::Unspecified, 0),
        (v1::TransferEffect::Copy, 1),
        (v1::TransferEffect::Move, 2),
    ];
    for (value, number) in effects {
        assert_eq!(value as i32, number);
    }
}

#[test]
fn enum_names_match_the_schema() {
    assert_eq!(
        v1::OperationOutcome::Committed.as_str_name(),
        "OPERATION_OUTCOME_COMMITTED"
    );
    assert_eq!(
        v1::VerificationEvidenceKind::ExternalSideEffectObservation.as_str_name(),
        "VERIFICATION_EVIDENCE_KIND_EXTERNAL_SIDE_EFFECT_OBSERVATION"
    );
    assert_eq!(
        v1::TransferEffect::Move.as_str_name(),
        "TRANSFER_EFFECT_MOVE"
    );
}

#[test]
fn result_field_numbers_are_frozen() {
    let refusal = v1::OperationResultEnvelope {
        detail: Some(v1::operation_result_envelope::Detail::Refusal(
            v1::RefusalInfo {
                code: "c".to_owned(),
                message: "m".to_owned(),
            },
        )),
        ..Default::default()
    };
    assert_eq!(hex::encode(&refusal.encode_to_vec()), "1a060a016312016d");
    let failure = v1::OperationResultEnvelope {
        detail: Some(v1::operation_result_envelope::Detail::Failure(
            v1::FailureInfo {
                code: String::new(),
                message: String::new(),
                is_transient: true,
            },
        )),
        ..Default::default()
    };
    assert_eq!(hex::encode(&failure.encode_to_vec()), "22021801");
    let evidence = v1::OperationResultEnvelope {
        evidence: vec![v1::VerificationEvidence {
            kind: 1,
            code: "c".to_owned(),
            description: "d".to_owned(),
            observed_at: Some(prost_types::Timestamp {
                seconds: 1,
                nanos: 0,
            }),
            artifact_reference: Some("a".to_owned()),
        }],
        ..Default::default()
    };
    assert_eq!(
        hex::encode(&evidence.encode_to_vec()),
        "2a0f08011201631a0164220208012a0161"
    );
}

#[test]
fn request_field_numbers_are_frozen() {
    let surface = v1::DropFilesRequest {
        target: Some(v1::TargetSelector {
            selector: Some(v1::target_selector::Selector::ApplicationSurface(
                v1::ApplicationSurfaceTarget {
                    process_image_name: "p".to_owned(),
                    window_class: Some("c".to_owned()),
                    window_title: Some("t".to_owned()),
                    hwnd_hint: Some(1),
                    process_id_hint: Some(2),
                },
            )),
        }),
        deadline: Some(prost_types::Timestamp {
            seconds: 1,
            nanos: 0,
        }),
        ..Default::default()
    };
    assert_eq!(
        hex::encode(&surface.encode_to_vec()),
        "220f120d0a01701201631a0174200128022a020801"
    );
}
