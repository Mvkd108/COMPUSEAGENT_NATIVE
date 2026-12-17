use std::io;
use std::process::{Command, Stdio};

use crate::mapping::DisplayServer;

const DEFAULT_MAX_WIDTH: u32 = 768;

#[derive(Clone, Debug)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub source_width: u32,
    pub source_height: u32,
    pub dhash: u64,
    pub png_bytes: Vec<u8>,
}

impl CapturedFrame {
    pub fn to_data_url(&self) -> String {
        format!("data:image/png;base64,{}", encode_base64(&self.png_bytes))
    }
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
        let frac = crop_frac.clamp(0.15, 0.85);
        let crop_w = ((src_w as f32 * frac).round() as u32).clamp(64.min(src_w), src_w);
        let crop_h = ((src_h as f32 * frac).round() as u32).clamp(64.min(src_h), src_h);
        let cx = ((src_w as f32) * (f32::from(cx_norm.min(1000)) / 1000.0)).round() as u32;
        let cy = ((src_h as f32) * (f32::from(cy_norm.min(1000)) / 1000.0)).round() as u32;
        let x0 = cx
            .saturating_sub(crop_w / 2)
            .min(src_w.saturating_sub(crop_w));
        let y0 = cy
            .saturating_sub(crop_h / 2)
            .min(src_h.saturating_sub(crop_h));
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
        let gx = (self.x0 as f64 + (f64::from(rx_norm.min(1000)) / 1000.0) * (self.crop_w as f64))
            / (self.src_w as f64);
        let gy = (self.y0 as f64 + (f64::from(ry_norm.min(1000)) / 1000.0) * (self.crop_h as f64))
            / (self.src_h as f64);
        (
            (gx * 1000.0).round().clamp(0.0, 1000.0) as u16,
            (gy * 1000.0).round().clamp(0.0, 1000.0) as u16,
        )
    }
}

pub fn crop_rgb(rgb: &[u8], mapping: CropMapping) -> Vec<u8> {
    let cw = mapping.crop_w as usize;
    let ch = mapping.crop_h as usize;
    let sw = mapping.src_w as usize;
    let x0 = mapping.x0 as usize;
    let y0 = mapping.y0 as usize;
    let mut out = vec![0u8; cw * ch * 3];
    for dy in 0..ch {
        let sy = y0 + dy;
        for dx in 0..cw {
            let sx = x0 + dx;
            let src = (sy * sw + sx) * 3;
            let dst = (dy * cw + dx) * 3;
            if src + 2 < rgb.len() {
                out[dst] = rgb[src];
                out[dst + 1] = rgb[src + 1];
                out[dst + 2] = rgb[src + 2];
            }
        }
    }
    out
}

pub fn crop_window_region_in_memory(
    window_id: Option<&str>,
    cx_norm: u16,
    cy_norm: u16,
    crop_frac: f32,
) -> io::Result<(CapturedFrame, CropMapping)> {
    let ppm = match DisplayServer::detect() {
        DisplayServer::Wayland => capture_ppm_wayland().or_else(|_| capture_ppm_x11(window_id))?,
        DisplayServer::X11 => capture_ppm_x11(window_id)?,
        DisplayServer::Unknown => {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "no X11 DISPLAY or WAYLAND_DISPLAY active",
            ));
        }
    };
    let (src_w, src_h, rgb) = parse_ppm_rgb(&ppm).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "could not decode captured PPM stream",
        )
    })?;
    let mapping = CropMapping::compute(src_w, src_h, cx_norm, cy_norm, crop_frac);
    let cropped = crop_rgb(&rgb, mapping);
    let dhash = perceptual_dhash_rgb(&cropped, mapping.crop_w, mapping.crop_h);
    let png_bytes = encode_rgb_png(mapping.crop_w, mapping.crop_h, &cropped);
    Ok((
        CapturedFrame {
            width: mapping.crop_w,
            height: mapping.crop_h,
            origin_x: mapping.x0 as i32,
            origin_y: mapping.y0 as i32,
            source_width: src_w,
            source_height: src_h,
            dhash,
            png_bytes,
        },
        mapping,
    ))
}

pub fn perceptual_dhash_rgb(rgb: &[u8], width: u32, height: u32) -> u64 {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgb.len() < w * h * 3 {
        return 0;
    }
    let mut lum = [[0u16; 9]; 8];
    for (gy, row) in lum.iter_mut().enumerate() {
        let sy = (gy * h) / 8;
        for (gx, cell) in row.iter_mut().enumerate() {
            let sx = (gx * w) / 9;
            let idx = (sy * w + sx) * 3;
            let r = u16::from(rgb[idx]);
            let g = u16::from(rgb[idx + 1]);
            let b = u16::from(rgb[idx + 2]);
            *cell = (r * 77 + g * 150 + b * 29) >> 8;
        }
    }
    let mut bits = 0u64;
    for row in &lum {
        for gx in 0..8 {
            bits = (bits << 1) | u64::from(row[gx] > row[gx + 1]);
        }
    }
    bits
}

pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

pub fn downscale_rgb(rgb: &[u8], src_w: u32, src_h: u32, max_width: u32) -> (u32, u32, Vec<u8>) {
    if src_w == 0 || src_h == 0 || max_width == 0 || src_w <= max_width {
        return (src_w, src_h, rgb.to_vec());
    }
    let scaled_h = ((u64::from(src_h) * u64::from(max_width)) / u64::from(src_w)).max(1);
    let dst_w = max_width;
    let dst_h = u32::try_from(scaled_h).unwrap_or(1);
    let mut out = Vec::with_capacity((dst_w as usize) * (dst_h as usize) * 3);
    for y in 0..dst_h {
        let sy = ((u64::from(y) * u64::from(src_h)) / u64::from(dst_h)) as usize;
        for x in 0..dst_w {
            let sx = ((u64::from(x) * u64::from(src_w)) / u64::from(dst_w)) as usize;
            let idx = (sy * (src_w as usize) + sx) * 3;
            out.push(rgb[idx]);
            out.push(rgb[idx + 1]);
            out.push(rgb[idx + 2]);
        }
    }
    (dst_w, dst_h, out)
}

pub fn parse_ppm_rgb(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if !bytes.starts_with(b"P6") {
        return None;
    }
    let mut pos = 2usize;
    let mut tokens = Vec::with_capacity(3);
    while tokens.len() < 3 && pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'#' {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }
        let start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if start == pos {
            return None;
        }
        let token = std::str::from_utf8(&bytes[start..pos]).ok()?;
        tokens.push(token.parse::<u32>().ok()?);
    }
    if tokens.len() != 3 || pos >= bytes.len() {
        return None;
    }
    let width = tokens[0];
    let height = tokens[1];
    let max_val = tokens[2];
    if width == 0 || height == 0 || (max_val != 255 && max_val != 65535) {
        return None;
    }
    pos += 1;
    let pixels = (width as usize).checked_mul(height as usize)?;
    let channels = pixels.checked_mul(3)?;
    if max_val == 255 {
        if bytes.len() < pos + channels {
            return None;
        }
        Some((width, height, bytes[pos..pos + channels].to_vec()))
    } else {
        let needed = channels.checked_mul(2)?;
        if bytes.len() < pos + needed {
            return None;
        }
        let mut rgb = Vec::with_capacity(channels);
        for chunk in bytes[pos..pos + needed].chunks_exact(2) {
            rgb.push(chunk[0]);
        }
        Some((width, height, rgb))
    }
}

pub fn frame_from_rgb(
    rgb: &[u8],
    src_w: u32,
    src_h: u32,
    max_width: u32,
) -> io::Result<CapturedFrame> {
    let target_w = if max_width == 0 {
        DEFAULT_MAX_WIDTH
    } else {
        max_width
    };
    let (width, height, scaled) = downscale_rgb(rgb, src_w, src_h, target_w);
    if width == 0 || height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "captured frame has zero dimensions",
        ));
    }
    let dhash = perceptual_dhash_rgb(&scaled, width, height);
    let png_bytes = encode_rgb_png(width, height, &scaled);
    Ok(CapturedFrame {
        width,
        height,
        origin_x: 0,
        origin_y: 0,
        source_width: src_w,
        source_height: src_h,
        dhash,
        png_bytes,
    })
}

pub fn capture_window_in_memory(
    window_id: Option<&str>,
    max_width: u32,
) -> io::Result<CapturedFrame> {
    let ppm = match DisplayServer::detect() {
        DisplayServer::Wayland => capture_ppm_wayland().or_else(|_| capture_ppm_x11(window_id))?,
        DisplayServer::X11 => capture_ppm_x11(window_id)?,
        DisplayServer::Unknown => {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "no X11 DISPLAY or WAYLAND_DISPLAY active",
            ));
        }
    };
    let (src_w, src_h, rgb) = parse_ppm_rgb(&ppm).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "could not decode captured PPM stream",
        )
    })?;
    frame_from_rgb(&rgb, src_w, src_h, max_width)
}

fn capture_ppm_wayland() -> io::Result<Vec<u8>> {
    let output = Command::new("grim")
        .args(["-t", "ppm", "-"])
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() && !output.stdout.is_empty() {
        Ok(output.stdout)
    } else {
        Err(io::Error::other("grim failed to capture Wayland output"))
    }
}

fn capture_ppm_x11(window_id: Option<&str>) -> io::Result<Vec<u8>> {
    let target = window_id.unwrap_or("root");
    let output = Command::new("import")
        .args(["-depth", "8", "-window", target, "ppm:-"])
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() && !output.stdout.is_empty() {
        return Ok(output.stdout);
    }
    if target != "root" {
        let root_output = Command::new("import")
            .args(["-depth", "8", "-window", "root", "ppm:-"])
            .stdin(Stdio::null())
            .output()?;
        if root_output.status.success() && !root_output.stdout.is_empty() {
            return Ok(root_output.stdout);
        }
    }
    Err(io::Error::other("import failed to capture X11 window"))
}

pub fn encode_rgb_png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 3;
    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0);
        let start = y * row_bytes;
        raw.extend_from_slice(&rgb[start..start + row_bytes]);
    }

    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0usize;
    while offset < raw.len() {
        let remaining = raw.len() - offset;
        let chunk_len = remaining.min(65535);
        let is_final = u8::from(offset + chunk_len == raw.len());
        zlib.push(is_final);
        let len16 = chunk_len as u16;
        zlib.extend_from_slice(&len16.to_le_bytes());
        zlib.extend_from_slice(&(!len16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let len = u32::try_from(data.len()).unwrap_or(0);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let b2 = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ppm_computes_dhash_and_encodes_png() {
        let mut ppm = b"P6\n18 16\n255\n".to_vec();
        for y in 0..16u8 {
            for x in 0..18u8 {
                let v = x.saturating_mul(14);
                ppm.extend_from_slice(&[v, y.saturating_mul(12), 40]);
            }
        }
        let (w, h, rgb) = parse_ppm_rgb(&ppm).expect("valid ppm");
        assert_eq!((w, h), (18, 16));
        let frame = frame_from_rgb(&rgb, w, h, 18).expect("frame");
        assert!(
            frame
                .png_bytes
                .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10])
        );
        assert!(frame.to_data_url().starts_with("data:image/png;base64,"));
        assert_eq!(hamming_distance(frame.dhash, frame.dhash), 0);

        let inverted: Vec<u8> = rgb.iter().map(|b| 255 - b).collect();
        let other_hash = perceptual_dhash_rgb(&inverted, w, h);
        assert!(hamming_distance(frame.dhash, other_hash) > 32);

        let mut ppm16 = b"P6\n2 1\n65535\n".to_vec();
        ppm16.extend_from_slice(&[
            0x12, 0x00, 0x34, 0x00, 0x56, 0x00, 0x78, 0x00, 0x9a, 0x00, 0xbc, 0x00,
        ]);
        let (w16, h16, rgb16) = parse_ppm_rgb(&ppm16).expect("valid 16-bit ppm");
        assert_eq!((w16, h16), (2, 1));
        assert_eq!(rgb16, vec![0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc]);
    }
}
