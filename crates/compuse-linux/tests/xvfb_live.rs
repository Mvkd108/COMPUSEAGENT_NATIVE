use compuse_linux::capture::{
    CropMapping, capture_window_in_memory, crop_rgb, frame_from_rgb, hamming_distance,
    perceptual_dhash_rgb,
};
use compuse_linux::mapping::DisplayServer;

#[test]
fn crop_mapping_4k_roundtrip_and_clamping() {
    let mapping = CropMapping::compute(3840, 2160, 500, 500, 0.4);
    assert_eq!(mapping.crop_w, 1536);
    assert_eq!(mapping.crop_h, 864);
    assert_eq!(mapping.map_local_to_global(500, 500), (500, 500));

    let corner = CropMapping::compute(3840, 2160, 0, 0, 0.35);
    assert_eq!((corner.x0, corner.y0), (0, 0));
    assert_eq!(corner.map_local_to_global(0, 0), (0, 0));

    let far = CropMapping::compute(3840, 2160, 1000, 1000, 0.35);
    assert_eq!(far.x0 + far.crop_w, 3840);
    assert_eq!(far.y0 + far.crop_h, 2160);
    assert_eq!(far.map_local_to_global(1000, 1000), (1000, 1000));

    let mut rgb = vec![0u8; 160 * 120 * 3];
    for y in 0..120 {
        for x in 0..160 {
            let idx = (y * 160 + x) * 3;
            rgb[idx] = (x % 256) as u8;
            rgb[idx + 1] = (y % 256) as u8;
            rgb[idx + 2] = 90;
        }
    }
    let m = CropMapping::compute(160, 120, 500, 500, 0.5);
    let cropped = crop_rgb(&rgb, m);
    assert_eq!(cropped.len(), (m.crop_w as usize) * (m.crop_h as usize) * 3);
    let frame = frame_from_rgb(&cropped, m.crop_w, m.crop_h, 768).expect("valid frame");
    assert_eq!(
        hamming_distance(
            frame.dhash,
            perceptual_dhash_rgb(&cropped, m.crop_w, m.crop_h)
        ),
        0
    );
}

#[test]
fn xvfb_live_root_capture_when_display_available() {
    if DisplayServer::detect() != DisplayServer::X11 {
        return;
    }
    let frame = capture_window_in_memory(Some("root"), 768).expect("X11 root capture");
    assert!(frame.width > 0 && frame.height > 0);
    assert!(
        frame
            .png_bytes
            .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10])
    );
}
