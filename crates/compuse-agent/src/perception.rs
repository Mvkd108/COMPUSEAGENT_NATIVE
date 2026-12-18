pub fn perceptual_dhash<const CHANNELS: usize>(pixels: &[u8], width: usize, height: usize) -> u64 {
    if CHANNELS < 3
        || width == 0
        || height == 0
        || width
            .checked_mul(height)
            .and_then(|count| count.checked_mul(CHANNELS))
            .is_none_or(|len| len > pixels.len())
    {
        return 0;
    }
    let luminance = |x: usize, y: usize| {
        let i = (y * width + x) * CHANNELS;
        (77 * u16::from(pixels[i]) + 150 * u16::from(pixels[i + 1]) + 29 * u16::from(pixels[i + 2]))
            >> 8
    };
    let mut bits = 0;
    for row in 0..8 {
        let y = row * height / 8;
        let mut left = luminance(0, y);
        for column in 1..9 {
            let right = luminance(column * width / 9, y);
            bits = (bits << 1) | u64::from(left > right);
            left = right;
        }
    }
    bits
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropMapping {
    pub x0: u32,
    pub y0: u32,
    pub crop_w: u32,
    pub crop_h: u32,
    pub src_w: u32,
    pub src_h: u32,
}

impl CropMapping {
    pub fn compute(src_w: u32, src_h: u32, cx_norm: u16, cy_norm: u16, crop_frac: f32) -> Self {
        let axis = |source: u32, center: u16| {
            let length = ((source as f32 * crop_frac.clamp(0.15, 0.85)).round() as u32)
                .clamp(64.min(source), source);
            let center = (source as f32 * (f32::from(center.min(1000)) / 1000.0)).round() as u32;
            (
                center.saturating_sub(length / 2).min(source - length),
                length,
            )
        };
        let (x0, crop_w) = axis(src_w, cx_norm);
        let (y0, crop_h) = axis(src_h, cy_norm);
        Self {
            x0,
            y0,
            crop_w,
            crop_h,
            src_w,
            src_h,
        }
    }

    pub fn map_local_to_global(&self, rx_norm: u16, ry_norm: u16) -> (u16, u16) {
        if self.src_w == 0 || self.src_h == 0 {
            return (rx_norm.min(1000), ry_norm.min(1000));
        }
        let axis = |offset: u32, length: u32, source: u32, local: u16| {
            let normalized = (f64::from(offset)
                + (f64::from(local.min(1000)) / 1000.0) * f64::from(length))
                / f64::from(source);
            (normalized * 1000.0).round().clamp(0.0, 1000.0) as u16
        };
        (
            axis(self.x0, self.crop_w, self.src_w, rx_norm),
            axis(self.y0, self.crop_h, self.src_h, ry_norm),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dhash_matches_for_rgb_and_padded_rgb_with_quantized_luminance() {
        let mut rgb = Vec::new();
        let mut rgbx = Vec::new();
        for row in 0..16 {
            for column in 0..18 {
                let pixel = match (row / 2, column / 2) {
                    (0, 0) => [0, 255, 0],
                    (2, 4) => [255, 0, 0],
                    (4, 2) => [1, 0, 0],
                    (7, 7) => [0, 0, 255],
                    _ => [0; 3],
                };
                rgb.extend(pixel);
                rgbx.extend([pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        let expected = (1 << 63) | (1 << 43) | 1;
        assert_eq!(perceptual_dhash::<3>(&rgb, 18, 16), expected);
        assert_eq!(perceptual_dhash::<4>(&rgbx, 18, 16), expected);
        assert_eq!(perceptual_dhash::<3>(&rgb[..12], 18, 16), 0);
    }

    #[test]
    fn native_4k_crop_vectors_cover_rounding_edges_and_back_projection() {
        let edge = CropMapping::compute(3840, 2160, 1000, 0, 0.28);
        assert_eq!(
            (edge.x0, edge.y0, edge.crop_w, edge.crop_h),
            (2765, 0, 1075, 605)
        );
        assert_eq!(edge.map_local_to_global(0, 0), (720, 0));
        assert_eq!(edge.map_local_to_global(1000, 1000), (1000, 280));
        let center = CropMapping::compute(3840, 2160, 500, 500, 0.28);
        assert_eq!((center.x0, center.y0), (1383, 778));
        assert_eq!(center.map_local_to_global(500, 500), (500, 500));
        let tiny = CropMapping::compute(42, 30, 500, 500, 0.28);
        assert_eq!((tiny.x0, tiny.y0, tiny.crop_w, tiny.crop_h), (0, 0, 42, 30));
    }
}
