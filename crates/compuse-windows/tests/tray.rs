#![cfg(windows)]

use compuse_windows::hud::parse_command;
use compuse_windows::tray::encode_tip;

#[test]
fn hud_command_parser_extracts_optional_app_prefix() {
    assert_eq!(
        parse_command("notepad.exe: type hello world"),
        Some((
            Some("notepad.exe".to_owned()),
            "type hello world".to_owned()
        ))
    );
    assert_eq!(
        parse_command("open settings"),
        Some((None, "open settings".to_owned()))
    );
    assert_eq!(parse_command("   "), None);
    assert_eq!(
        parse_command("reply: send the link at 3:00pm"),
        Some((
            Some("reply".to_owned()),
            "send the link at 3:00pm".to_owned()
        ))
    );
    assert_eq!(
        parse_command("send message: hello"),
        Some((None, "send message: hello".to_owned()))
    );
}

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
