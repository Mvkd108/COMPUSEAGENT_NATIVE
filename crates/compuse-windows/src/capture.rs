#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;

pub use compuse_agent::perception::CropMapping;
use compuse_agent::perception::perceptual_dhash;
use windows::Win32::Foundation::{HGLOBAL, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HGDIOBJ, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppRGB,
    IWICBitmapFrameEncode, IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic};

const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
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

pub fn perceptual_dhash_rgb(rgb: &[u8], width: u32, height: u32) -> u64 {
    perceptual_dhash::<3>(rgb, width as usize, height as usize)
}

pub fn hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

impl CapturedFrame {
    pub fn to_data_url(&self) -> String {
        format!("data:image/png;base64,{}", encode_base64(&self.png_bytes))
    }
}

pub fn crop_bgra_to_rgb(bgra: &[u8], mapping: CropMapping) -> Vec<u8> {
    let cw = mapping.crop_w as usize;
    let ch = mapping.crop_h as usize;
    let sw = mapping.src_w as usize;
    let x0 = mapping.x0 as usize;
    let y0 = mapping.y0 as usize;
    let mut rgb = vec![0u8; cw * ch * 3];
    for dy in 0..ch {
        let sy = y0 + dy;
        for dx in 0..cw {
            let sx = x0 + dx;
            let src = (sy * sw + sx) * 4;
            let dst = (dy * cw + dx) * 3;
            if src + 2 < bgra.len() {
                rgb[dst] = bgra[src + 2];
                rgb[dst + 1] = bgra[src + 1];
                rgb[dst + 2] = bgra[src];
            }
        }
    }
    rgb
}

pub fn crop_window_region_png(
    hwnd_raw: isize,
    cx_norm: u16,
    cy_norm: u16,
    crop_frac: f32,
) -> io::Result<(CapturedFrame, CropMapping)> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return Err(io::Error::other("cannot capture a minimized window"));
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .map_err(|error| io::Error::other(format!("GetWindowRect failed: {error}")))?;
    let src_w = u32::try_from(rect.right - rect.left).unwrap_or(0);
    let src_h = u32::try_from(rect.bottom - rect.top).unwrap_or(0);
    if src_w == 0 || src_h == 0 {
        return Err(io::Error::other("window has zero visible area"));
    }
    let bgra = capture_print_window(hwnd, src_w, src_h)
        .filter(|buf| !is_blank_bgra(buf, src_w, src_h))
        .or_else(|| capture_screen_rect(rect.left, rect.top, src_w, src_h))
        .ok_or_else(|| io::Error::other("window capture returned empty pixels"))?;
    let mapping = CropMapping::compute(src_w, src_h, cx_norm, cy_norm, crop_frac);
    let rgb = crop_bgra_to_rgb(&bgra, mapping);
    let dhash = perceptual_dhash_rgb(&rgb, mapping.crop_w, mapping.crop_h);
    let png_bytes = encode_rgb_png(mapping.crop_w, mapping.crop_h, &rgb);
    Ok((
        CapturedFrame {
            width: mapping.crop_w,
            height: mapping.crop_h,
            origin_x: rect.left + mapping.x0 as i32,
            origin_y: rect.top + mapping.y0 as i32,
            source_width: src_w,
            source_height: src_h,
            dhash,
            png_bytes,
        },
        mapping,
    ))
}

pub fn capture_window_png(hwnd_raw: isize, max_width: Option<u32>) -> io::Result<CapturedFrame> {
    capture_window_png_inner(hwnd_raw, max_width, false)
}

pub fn capture_window_png_with_grid(
    hwnd_raw: isize,
    max_width: Option<u32>,
) -> io::Result<CapturedFrame> {
    capture_window_png_inner(hwnd_raw, max_width, true)
}

pub fn capture_window_jpeg_with_dhash(
    hwnd_raw: isize,
    max_width: Option<u32>,
) -> io::Result<(u64, String)> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return Err(io::Error::other("cannot capture a minimized window"));
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .map_err(|error| io::Error::other(format!("GetWindowRect failed: {error}")))?;
    let src_w = u32::try_from(rect.right - rect.left).unwrap_or(0);
    let src_h = u32::try_from(rect.bottom - rect.top).unwrap_or(0);
    if src_w == 0 || src_h == 0 {
        return Err(io::Error::other("window has zero visible area"));
    }
    let bgra = capture_print_window(hwnd, src_w, src_h)
        .filter(|buf| !is_blank_bgra(buf, src_w, src_h))
        .or_else(|| capture_screen_rect(rect.left, rect.top, src_w, src_h))
        .ok_or_else(|| io::Error::other("window capture returned empty pixels"))?;
    let limit = max_width.unwrap_or(DEFAULT_MAX_WIDTH).max(64);
    let (out_w, out_h, rgb) = downscale_bgra_to_rgb(&bgra, src_w, src_h, limit);
    let dhash = perceptual_dhash_rgb(&rgb, out_w, out_h);
    let data_url = if let Some(jpeg) = encode_rgb_jpeg(out_w, out_h, &rgb) {
        format!("data:image/jpeg;base64,{}", encode_base64(&jpeg))
    } else {
        let png = encode_rgb_png(out_w, out_h, &rgb);
        format!("data:image/png;base64,{}", encode_base64(&png))
    };
    Ok((dhash, data_url))
}

pub fn capture_window_jpeg_data_url(hwnd_raw: isize, max_width: Option<u32>) -> io::Result<String> {
    capture_window_jpeg_with_dhash(hwnd_raw, max_width).map(|(_, url)| url)
}

pub fn encode_rgb_jpeg(width: u32, height: u32, rgb: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgb.len() < (width as usize) * (height as usize) * 3 {
        return None;
    }
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let need_uninit = com_hr.is_ok();
    let result = encode_rgb_jpeg_inner(width, height, rgb);
    if need_uninit {
        unsafe {
            CoUninitialize();
        }
    }
    result
}

fn encode_rgb_jpeg_inner(width: u32, height: u32, rgb: &[u8]) -> Option<Vec<u8>> {
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let stream = unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) }.ok()?;
    let encoder =
        unsafe { factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()) }.ok()?;
    unsafe { encoder.Initialize(&stream, WICBitmapEncoderNoCache) }.ok()?;
    let mut frame: Option<IWICBitmapFrameEncode> = None;
    unsafe { encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()) }.ok()?;
    let frame = frame?;
    unsafe { frame.Initialize(None) }.ok()?;
    unsafe { frame.SetSize(width, height) }.ok()?;
    let mut pixel_format = GUID_WICPixelFormat24bppRGB;
    unsafe { frame.SetPixelFormat(&mut pixel_format) }.ok()?;
    let stride = width.checked_mul(3)?;
    unsafe { frame.WritePixels(height, stride, rgb) }.ok()?;
    unsafe { frame.Commit() }.ok()?;
    unsafe { encoder.Commit() }.ok()?;
    let hglobal = unsafe { GetHGlobalFromStream(&stream) }.ok()?;
    let len = unsafe { GlobalSize(hglobal) };
    if len == 0 {
        return None;
    }
    let ptr = unsafe { GlobalLock(hglobal) } as *const u8;
    if ptr.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
    let _ = unsafe { GlobalUnlock(hglobal) };
    Some(bytes)
}

pub fn capture_window_visual_hash(hwnd_raw: isize) -> Option<u64> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return None;
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    let src_w = u32::try_from(rect.right - rect.left).ok()?;
    let src_h = u32::try_from(rect.bottom - rect.top).ok()?;
    if src_w == 0 || src_h == 0 {
        return None;
    }
    let bgra = capture_print_window(hwnd, src_w, src_h)
        .filter(|buf| !is_blank_bgra(buf, src_w, src_h))
        .or_else(|| capture_screen_rect(rect.left, rect.top, src_w, src_h))?;
    let (_, _, rgb) = downscale_bgra_to_rgb(&bgra, src_w, src_h, 256);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in rgb {
        hash ^= u64::from(byte & 0xF8);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Some(hash)
}

fn capture_window_png_inner(
    hwnd_raw: isize,
    max_width: Option<u32>,
    with_grid: bool,
) -> io::Result<CapturedFrame> {
    let hwnd = HWND(hwnd_raw as *mut c_void);
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return Err(io::Error::other("cannot capture a minimized window"));
    }
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .map_err(|error| io::Error::other(format!("GetWindowRect failed: {error}")))?;
    let src_w = u32::try_from(rect.right - rect.left).unwrap_or(0);
    let src_h = u32::try_from(rect.bottom - rect.top).unwrap_or(0);
    if src_w == 0 || src_h == 0 {
        return Err(io::Error::other("window has zero visible area"));
    }

    let bgra = capture_print_window(hwnd, src_w, src_h)
        .filter(|buf| !is_blank_bgra(buf, src_w, src_h))
        .or_else(|| capture_screen_rect(rect.left, rect.top, src_w, src_h))
        .ok_or_else(|| io::Error::other("window capture returned empty pixels"))?;

    let limit = max_width.unwrap_or(DEFAULT_MAX_WIDTH).max(64);
    let (out_w, out_h, mut rgb) = downscale_bgra_to_rgb(&bgra, src_w, src_h, limit);
    if with_grid {
        draw_normalized_grid(&mut rgb, out_w, out_h);
    }
    let dhash = perceptual_dhash_rgb(&rgb, out_w, out_h);
    let png_bytes = encode_rgb_png(out_w, out_h, &rgb);
    Ok(CapturedFrame {
        width: out_w,
        height: out_h,
        origin_x: rect.left,
        origin_y: rect.top,
        source_width: src_w,
        source_height: src_h,
        dhash,
        png_bytes,
    })
}

pub fn draw_normalized_grid(rgb: &mut [u8], width: u32, height: u32) {
    let w = width as usize;
    let h = height as usize;
    if w < 20 || h < 20 || rgb.len() < w * h * 3 {
        return;
    }
    let blend = |buf: &mut [u8], x: usize, y: usize| {
        let idx = (y * w + x) * 3;
        buf[idx] = ((u16::from(buf[idx]) + 255) / 2) as u8;
        buf[idx + 1] = ((u16::from(buf[idx + 1]) + 80) / 2) as u8;
        buf[idx + 2] = ((u16::from(buf[idx + 2]) + 80) / 2) as u8;
    };
    for step in 1..10 {
        let gx = (w * step) / 10;
        let gy = (h * step) / 10;
        for y in (0..h).step_by(2) {
            blend(rgb, gx, y);
        }
        for x in (0..w).step_by(2) {
            blend(rgb, x, gy);
        }
    }
}

fn capture_print_window(hwnd: HWND, width: u32, height: u32) -> Option<Vec<u8>> {
    let screen_dc = unsafe { GetDC(None) };
    if screen_dc.is_invalid() {
        return None;
    }
    let mem_dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
    if mem_dc.is_invalid() {
        unsafe {
            let _ = ReleaseDC(None, screen_dc);
        }
        return None;
    }
    let bmp = unsafe {
        CreateCompatibleBitmap(
            screen_dc,
            i32::try_from(width).ok()?,
            i32::try_from(height).ok()?,
        )
    };
    if bmp.is_invalid() {
        unsafe {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
        }
        return None;
    }
    let old = unsafe { SelectObject(mem_dc, HGDIOBJ(bmp.0)) };
    let printed = unsafe { PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT) }.as_bool();
    let pixels = if printed {
        read_dib_bgra(mem_dc, bmp, width, height)
    } else {
        None
    };
    unsafe {
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
    pixels
}

fn capture_screen_rect(x: i32, y: i32, width: u32, height: u32) -> Option<Vec<u8>> {
    let screen_dc = unsafe { GetDC(None) };
    if screen_dc.is_invalid() {
        return None;
    }
    let mem_dc = unsafe { CreateCompatibleDC(Some(screen_dc)) };
    if mem_dc.is_invalid() {
        unsafe {
            let _ = ReleaseDC(None, screen_dc);
        }
        return None;
    }
    let bmp = unsafe {
        CreateCompatibleBitmap(
            screen_dc,
            i32::try_from(width).ok()?,
            i32::try_from(height).ok()?,
        )
    };
    if bmp.is_invalid() {
        unsafe {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
        }
        return None;
    }
    let old = unsafe { SelectObject(mem_dc, HGDIOBJ(bmp.0)) };
    let blitted = unsafe {
        BitBlt(
            mem_dc,
            0,
            0,
            i32::try_from(width).ok()?,
            i32::try_from(height).ok()?,
            Some(screen_dc),
            x,
            y,
            SRCCOPY,
        )
    }
    .is_ok();
    let pixels = if blitted {
        read_dib_bgra(mem_dc, bmp, width, height)
    } else {
        None
    };
    unsafe {
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
    }
    pixels
}

fn read_dib_bgra(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    bmp: windows::Win32::Graphics::Gdi::HBITMAP,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
            biWidth: i32::try_from(width).ok()?,
            biHeight: -i32::try_from(height).ok()?,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let byte_len = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(4)?;
    let mut buf = vec![0u8; byte_len];
    let lines = unsafe {
        GetDIBits(
            hdc,
            bmp,
            0,
            height,
            Some(buf.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    (lines > 0).then_some(buf)
}

pub fn is_blank_bgra(bgra: &[u8], width: u32, height: u32) -> bool {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || bgra.len() < w * h * 4 {
        return true;
    }
    let pixel = |x: usize, y: usize| -> [u8; 3] {
        let i = (y * w + x) * 4;
        [bgra[i], bgra[i + 1], bgra[i + 2]]
    };
    let first = pixel(w / 2, h / 2);
    for row in 1..8 {
        for col in 1..8 {
            if pixel((w * col) / 8, (h * row) / 8) != first {
                return false;
            }
        }
    }
    true
}

pub fn downscale_bgra_to_rgb(
    bgra: &[u8],
    src_w: u32,
    src_h: u32,
    max_width: u32,
) -> (u32, u32, Vec<u8>) {
    let (dst_w, dst_h) = if src_w <= max_width {
        (src_w, src_h)
    } else {
        let scaled_h = ((u64::from(src_h) * u64::from(max_width)) / u64::from(src_w)).max(1);
        (max_width, u32::try_from(scaled_h).unwrap_or(1))
    };
    let mut rgb = Vec::with_capacity((dst_w as usize) * (dst_h as usize) * 3);
    for y in 0..dst_h {
        let sy = ((u64::from(y) * u64::from(src_h)) / u64::from(dst_h)) as usize;
        for x in 0..dst_w {
            let sx = ((u64::from(x) * u64::from(src_w)) / u64::from(dst_w)) as usize;
            let idx = (sy * (src_w as usize) + sx) * 4;
            rgb.push(bgra[idx + 2]);
            rgb.push(bgra[idx + 1]);
            rgb.push(bgra[idx]);
        }
    }
    (dst_w, dst_h, rgb)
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
