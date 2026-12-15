#![cfg(windows)]

use compuse_windows::capture::{
    downscale_bgra_to_rgb, encode_base64, encode_rgb_png, is_blank_bgra,
};
use compuse_windows::voice::encode_pcm_wav;

#[test]
fn wav_encoder_writes_valid_riff_header() {
    let pcm = vec![0u8; 320];
    let wav = encode_pcm_wav(&pcm, 16_000, 1, 16);
    assert_eq!(&wav[0..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(&wav[12..16], b"fmt ");
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(wav.len(), 44 + 320);
}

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
