#![cfg(windows)]

use compuse_windows::capture::{
    downscale_bgra_to_rgb, encode_base64, encode_rgb_png, is_blank_bgra,
};

#[test]
fn png_encoder_produces_valid_signature_chunks_and_base64() {
    let rgb = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
    let png = encode_rgb_png(2, 2, &rgb);
    assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    assert_eq!(&png[12..16], b"IHDR");
    assert!(png.windows(4).any(|w| w == b"IDAT"));
    assert!(png.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82]));
    assert_eq!(encode_base64(b"compuse"), "Y29tcHVzZQ==");
}

#[test]
fn blank_detector_and_downscaler_handle_bgra_buffers() {
    let flat = vec![0x20u8; 16 * 16 * 4];
    assert!(is_blank_bgra(&flat, 16, 16));

    let mut varied = flat;
    varied[(2 * 16 + 2) * 4] = 0xff;
    assert!(!is_blank_bgra(&varied, 16, 16));

    let (w, h, rgb) = downscale_bgra_to_rgb(&varied, 16, 16, 8);
    assert_eq!((w, h), (8, 8));
    assert_eq!(rgb.len(), 8 * 8 * 3);
}
