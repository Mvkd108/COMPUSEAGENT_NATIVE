use compuse_contracts::{CorrelationId, CorrelationIdError, Uuid};

const CANONICAL: &str = "abcdef01-2345-6789-abcd-ef0123456789";
const NIL: &str = "00000000-0000-0000-0000-000000000000";

#[test]
fn generate_returns_distinct_non_nil_identifiers() {
    let first = CorrelationId::generate();
    let second = CorrelationId::generate();
    assert!(!first.as_uuid().is_nil());
    assert_ne!(first, second);
}

#[test]
fn from_uuid_rejects_nil_and_accepts_other_values() {
    assert_eq!(
        CorrelationId::from_uuid(Uuid::nil()),
        Err(CorrelationIdError::Empty)
    );
    let value = Uuid::parse_str(CANONICAL).unwrap();
    assert_eq!(CorrelationId::from_uuid(value).unwrap().as_uuid(), value);
}

#[test]
fn canonical_form_parses_and_round_trips() {
    let parsed = CorrelationId::parse(CANONICAL).unwrap();
    assert_eq!(parsed.to_string(), CANONICAL);
    assert_eq!(CANONICAL.parse::<CorrelationId>().unwrap(), parsed);
}

#[test]
fn uppercase_input_is_accepted_and_formatted_lowercase() {
    let parsed = CorrelationId::parse("ABCDEF01-2345-6789-ABCD-EF0123456789").unwrap();
    assert_eq!(parsed.to_string(), CANONICAL);
}

#[test]
fn equal_values_are_equal() {
    assert_eq!(
        CorrelationId::parse(CANONICAL).unwrap(),
        CorrelationId::parse(CANONICAL).unwrap()
    );
}

#[test]
fn nil_identifier_is_rejected() {
    assert_eq!(CorrelationId::parse(NIL), Err(CorrelationIdError::Empty));
}

#[test]
fn non_canonical_forms_are_rejected() {
    let padded = [
        format!(" {CANONICAL}"),
        format!("{CANONICAL} "),
        format!(" {CANONICAL} "),
        format!("\t{CANONICAL}"),
        format!("{CANONICAL}\r\n"),
        format!("{CANONICAL}\n"),
    ];
    let malformed = [
        "",
        "   ",
        "not-a-guid",
        "{abcdef01-2345-6789-abcd-ef0123456789}",
        "(abcdef01-2345-6789-abcd-ef0123456789)",
        "abcdef0123456789abcdef0123456789",
        "urn:uuid:abcdef01-2345-6789-abcd-ef0123456789",
        "abcdef01-2345-6789-abcd-ef012345678g",
        "abcdef0112345-6789-abcd-ef0123456789",
    ];
    for value in padded.iter().map(String::as_str).chain(malformed) {
        assert_eq!(
            CorrelationId::parse(value),
            Err(CorrelationIdError::NotCanonical),
            "{value:?}"
        );
    }
}
