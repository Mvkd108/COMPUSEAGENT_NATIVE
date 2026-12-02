use compuse_contracts::text::{is_whitespace_only, ordinal_ignore_case_key, utf16_len};

const DOTNET_IS_WHITESPACE: [u32; 25] = [
    0x0009, 0x000A, 0x000B, 0x000C, 0x000D, 0x0020, 0x0085, 0x00A0, 0x1680, 0x2000, 0x2001, 0x2002,
    0x2003, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200A, 0x2028, 0x2029, 0x202F, 0x205F,
    0x3000,
];

#[test]
fn rust_whitespace_equals_the_documented_dotnet_set_for_every_scalar_value() {
    let rust: Vec<u32> = (0..=char::MAX as u32)
        .filter_map(char::from_u32)
        .filter(|character| character.is_whitespace())
        .map(u32::from)
        .collect();
    assert_eq!(rust, DOTNET_IS_WHITESPACE);
}

#[test]
fn whitespace_only_detection() {
    assert!(is_whitespace_only("\u{3000}\u{85}\t"));
    assert!(!is_whitespace_only("\u{200B}"));
    assert!(!is_whitespace_only(" a "));
}

#[test]
fn utf16_length_counts_surrogate_pairs_as_two() {
    assert_eq!(utf16_len("a😀é"), 4);
}

#[test]
fn ordinal_ignore_case_uses_single_character_uppercase_only() {
    assert_eq!(ordinal_ignore_case_key("straße"), "STRAßE");
    assert_eq!(ordinal_ignore_case_key("éclair"), "ÉCLAIR");
    assert_eq!(ordinal_ignore_case_key("ﬀ"), "ﬀ");
}
