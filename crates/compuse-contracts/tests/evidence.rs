use compuse_contracts::{
    EvidenceError, UtcInstant, VerificationEvidence, VerificationEvidenceKind,
};

fn instant() -> UtcInstant {
    UtcInstant::from_unix(1_767_225_600, 123_456_700).unwrap()
}

fn evidence(
    code: &str,
    description: &str,
    artifact: Option<&str>,
) -> Result<VerificationEvidence, EvidenceError> {
    VerificationEvidence::new(
        VerificationEvidenceKind::DiagnosticArtifact,
        code,
        description,
        instant(),
        artifact.map(str::to_owned),
    )
}

#[test]
fn valid_evidence_preserves_every_value() {
    let item = evidence(
        "trace_captured",
        "A diagnostic artifact was captured.",
        Some("diag://trace"),
    )
    .unwrap();
    assert_eq!(item.kind(), VerificationEvidenceKind::DiagnosticArtifact);
    assert_eq!(item.code(), "trace_captured");
    assert_eq!(item.description(), "A diagnostic artifact was captured.");
    assert_eq!(item.observed_at(), instant());
    assert_eq!(item.artifact_reference(), Some("diag://trace"));
}

#[test]
fn artifact_reference_is_optional() {
    assert_eq!(
        evidence("drop_observed", "Observed.", None)
            .unwrap()
            .artifact_reference(),
        None
    );
}

#[test]
fn invalid_values_are_rejected_in_field_order() {
    assert_eq!(
        evidence("", "Observed.", None),
        Err(EvidenceError::InvalidCode)
    );
    assert_eq!(
        evidence("Bad", "", Some("")),
        Err(EvidenceError::InvalidCode)
    );
    assert_eq!(
        evidence("ok", "   ", None),
        Err(EvidenceError::InvalidDescription)
    );
    assert_eq!(
        evidence("ok", "Observed.", Some("")),
        Err(EvidenceError::InvalidArtifactReference)
    );
    assert_eq!(
        evidence("ok", "Observed.", Some("  ")),
        Err(EvidenceError::InvalidArtifactReference)
    );
    let overlength = "a".repeat(2049);
    assert_eq!(
        evidence("ok", "Observed.", Some(&overlength)),
        Err(EvidenceError::InvalidArtifactReference)
    );
    assert!(evidence("ok", "Observed.", Some(&"a".repeat(2048))).is_ok());
}
