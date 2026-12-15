#![cfg(windows)]

use compuse_windows::tray::encode_tip;

#[test]
fn tray_tooltip_encodes_utf16_and_truncates_with_nul() {
    let short = encode_tip("Compuse — Watching");
    assert_eq!(short[short.len() - 1], 0);
    let decoded = String::from_utf16_lossy(
        short
            .split(|unit| *unit == 0)
            .next()
            .expect("NUL terminator"),
    );
    assert_eq!(decoded, "Compuse — Watching");

    let long_text = "x".repeat(200);
    let long = encode_tip(&long_text);
    assert_eq!(long[127], 0);
    assert_eq!(long[126], u16::from(b'x'));
}
