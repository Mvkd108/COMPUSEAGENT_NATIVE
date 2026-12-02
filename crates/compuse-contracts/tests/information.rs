use compuse_contracts::{FailureInfo, InfoError, RefusalInfo};

const CODE: &str = "policy_denied";
const MESSAGE: &str = "The operation was intentionally not attempted.";

#[test]
fn refusal_preserves_values() {
    let refusal = RefusalInfo::new(CODE, MESSAGE).unwrap();
    assert_eq!(refusal.code(), CODE);
    assert_eq!(refusal.message(), MESSAGE);
}

#[test]
fn failure_preserves_values_and_transient_flag() {
    let transient = FailureInfo::new("timeout_expired", MESSAGE, true).unwrap();
    assert_eq!(transient.code(), "timeout_expired");
    assert_eq!(transient.message(), MESSAGE);
    assert!(transient.is_transient());
    assert!(
        !FailureInfo::new(CODE, MESSAGE, false)
            .unwrap()
            .is_transient()
    );
}

#[test]
fn surrounding_whitespace_in_messages_is_preserved() {
    let message = "  leading and trailing  ";
    assert_eq!(RefusalInfo::new(CODE, message).unwrap().message(), message);
}

#[test]
fn invalid_codes_are_rejected() {
    let overlength = format!("a{}", "b".repeat(64));
    for code in [
        "",
        "   ",
        "Policy_denied",
        "Denied",
        "policy-denied",
        "policy.denied",
        "policy_dénied",
        "код",
        "1abc",
        "_abc",
        overlength.as_str(),
    ] {
        assert_eq!(
            RefusalInfo::new(code, MESSAGE),
            Err(InfoError::InvalidCode),
            "{code:?}"
        );
        assert_eq!(
            FailureInfo::new(code, MESSAGE, false),
            Err(InfoError::InvalidCode),
            "{code:?}"
        );
    }
}

#[test]
fn maximum_length_code_is_accepted() {
    let maximum = format!("a{}", "b".repeat(63));
    assert_eq!(
        RefusalInfo::new(maximum.as_str(), MESSAGE).unwrap().code(),
        maximum
    );
}

#[test]
fn invalid_messages_are_rejected() {
    let overlength = "m".repeat(1025);
    for message in ["", "   ", "\t", "\u{3000}", overlength.as_str()] {
        assert_eq!(
            RefusalInfo::new(CODE, message),
            Err(InfoError::InvalidMessage),
            "{message:?}"
        );
        assert_eq!(
            FailureInfo::new(CODE, message, true),
            Err(InfoError::InvalidMessage),
            "{message:?}"
        );
    }
}

#[test]
fn message_length_counts_utf16_code_units() {
    assert!(RefusalInfo::new(CODE, "m".repeat(1024)).is_ok());
    assert!(RefusalInfo::new(CODE, "😀".repeat(512)).is_ok());
    assert_eq!(
        RefusalInfo::new(CODE, format!("{}m", "😀".repeat(512))),
        Err(InfoError::InvalidMessage)
    );
}

#[test]
fn code_is_checked_before_message() {
    assert_eq!(RefusalInfo::new("", ""), Err(InfoError::InvalidCode));
}
