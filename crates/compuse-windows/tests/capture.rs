#![cfg(windows)]

use compuse_windows::capture::{
    downscale_bgra_to_rgb, draw_normalized_grid, encode_base64, encode_rgb_png, is_blank_bgra,
};

#[test]
fn normalized_grid_draws_visible_guides_without_panicking() {
    let mut rgb = vec![0u8; 100 * 100 * 3];
    draw_normalized_grid(&mut rgb, 100, 100);
    let non_zero = rgb.iter().filter(|&&b| b > 0).count();
    assert!(non_zero > 500, "expected grid pixels, got {non_zero}");
}
use compuse_windows::voice::{VadConfig, VadTracker, encode_pcm_wav, rms_pcm16};

#[test]
fn vad_stops_after_speech_followed_by_silence() {
    let loud_sample = 2000i16.to_le_bytes();
    let loud_chunk: Vec<u8> = loud_sample.into_iter().cycle().take(320).collect();
    let quiet_chunk = vec![0u8; 320];
    assert!(rms_pcm16(&loud_chunk) > 1500.0);
    assert_eq!(rms_pcm16(&quiet_chunk), 0.0);

    let mut vad = VadTracker::new(VadConfig {
        speech_rms_threshold: 650.0,
        silence_rms_threshold: 450.0,
        trailing_silence_ms: 400,
        min_record_ms: 500,
    });
    assert!(!vad.feed(&quiet_chunk, 200));
    assert!(!vad.feed(&loud_chunk, 200));
    assert!(!vad.feed(&quiet_chunk, 200));
    assert!(vad.feed(&quiet_chunk, 200));
}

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

#[test]
fn crop_mapping_preserves_center_and_clamps_edges() {
    let center = compuse_windows::capture::CropMapping::compute(3840, 2160, 500, 500, 0.28);
    assert_eq!(center.map_local_to_global(500, 500), (500, 500));

    let corner = compuse_windows::capture::CropMapping::compute(3840, 2160, 990, 10, 0.28);
    assert_eq!(corner.x0 + corner.crop_w, 3840);
    assert_eq!(corner.y0, 0);
    assert_eq!(corner.map_local_to_global(1000, 0), (1000, 0));
}

#[test]
fn tts_sanitizer_strips_markdown_and_caps_length() {
    let cleaned = compuse_windows::tts::sanitize_speech("**Hello** `world`\n# Title  [ok]");
    assert_eq!(cleaned, "Hello world Title ok");
    let long = "a".repeat(500);
    assert!(compuse_windows::tts::sanitize_speech(&long).len() <= 260);
}

#[test]
fn perceptual_dhash_distinguishes_different_frames_and_matches_similar_ones() {
    let w = 36u32;
    let h = 32u32;
    let mut grad_lr = vec![0u8; (w * h * 3) as usize];
    let mut grad_rl = vec![0u8; (w * h * 3) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 3) as usize;
            let v = ((x * 255) / w) as u8;
            grad_lr[idx] = v;
            grad_lr[idx + 1] = v;
            grad_lr[idx + 2] = v;
            let inv = 255 - v;
            grad_rl[idx] = inv;
            grad_rl[idx + 1] = inv;
            grad_rl[idx + 2] = inv;
        }
    }
    let h1 = compuse_windows::capture::perceptual_dhash_rgb(&grad_lr, w, h);
    let h2 = compuse_windows::capture::perceptual_dhash_rgb(&grad_rl, w, h);
    assert_eq!(compuse_windows::capture::hamming_distance(h1, h1), 0);
    assert!(compuse_windows::capture::hamming_distance(h1, h2) >= 32);
}

#[test]
fn orb_rms_level_clamps_smoothly_to_unit_interval() {
    assert_eq!(compuse_windows::orb::rms_to_orb_level(0.0), 0.0);
    assert_eq!(compuse_windows::orb::rms_to_orb_level(100.0), 0.0);
    let mid = compuse_windows::orb::rms_to_orb_level(1900.0);
    assert!(mid > 0.4 && mid < 0.6);
    assert_eq!(compuse_windows::orb::rms_to_orb_level(20_000.0), 1.0);
}

#[test]
fn wic_jpeg_encoder_produces_compact_jpeg() {
    let width = 320u32;
    let height = 180u32;
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    for (idx, byte) in rgb.iter_mut().enumerate() {
        *byte = ((idx * 37) % 251) as u8;
    }
    let jpeg = compuse_windows::capture::encode_rgb_jpeg(width, height, &rgb).unwrap();
    assert!(jpeg.starts_with(&[0xFF, 0xD8]));
    assert!(jpeg.ends_with(&[0xFF, 0xD9]));
    let png = compuse_windows::capture::encode_rgb_png(width, height, &rgb);
    assert!(jpeg.len() * 3 < png.len());
}
