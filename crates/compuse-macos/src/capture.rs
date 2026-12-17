#![allow(unsafe_code)]

use std::io;
use std::sync::mpsc;
use std::time::Duration;

use base64::{Engine, prelude::BASE64_STANDARD};
use block2::RcBlock;
use compuse_agent::Backend;
pub use compuse_agent::perception::CropMapping;
use compuse_agent::perception::perceptual_dhash;
use objc2::AnyThread;
use objc2_core_foundation::{CFMutableData, CFRetained, CFString, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapContextGetData, CGColorSpace,
    CGContext, CGImage, CGImageAlphaInfo, CGInterpolationQuality, CGMainDisplayID,
    CGPreflightScreenCaptureAccess, CGRectNull, CGRequestScreenCaptureAccess, CGWindowImageOption,
    CGWindowListOption,
};
use objc2_foundation::{NSError, NSProcessInfo};
use objc2_image_io::CGImageDestination;
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};

use crate::MacBackend;

pub struct CapturedFrame {
    pub width: usize,
    pub height: usize,
    pub source_width: usize,
    pub source_height: usize,
    pub crop: Option<CropMapping>,
    pub dhash: u64,
    pub png_bytes: Vec<u8>,
}

impl CapturedFrame {
    pub fn to_data_url(&self) -> String {
        format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(&self.png_bytes)
        )
    }
}

fn area(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
}

fn render(image: &CGImage, width: usize, height: usize) -> io::Result<CFRetained<CGContext>> {
    let color =
        CGColorSpace::new_device_rgb().ok_or_else(|| io::Error::other("no RGB color space"))?;
    let context = unsafe {
        CGBitmapContextCreate(
            std::ptr::null_mut(),
            width,
            height,
            8,
            width * 4,
            Some(&color),
            CGImageAlphaInfo::NoneSkipLast.0,
        )
    }
    .ok_or_else(|| io::Error::other("could not allocate bitmap"))?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::Low);
    CGContext::draw_image(
        Some(&context),
        area(0.0, 0.0, width as f64, height as f64),
        Some(image),
    );
    Ok(context)
}

fn encode(
    image: &CGImage,
    max_width: Option<u32>,
    zoom: Option<(u16, u16, f64)>,
) -> io::Result<CapturedFrame> {
    let source_width = CGImage::width(Some(image));
    let source_height = CGImage::height(Some(image));
    if source_width == 0 || source_height == 0 {
        return Err(io::Error::other("empty screenshot"));
    }
    let crop = zoom
        .map(|(x, y, fraction)| {
            if x > 1000 || y > 1000 || !fraction.is_finite() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid crop"));
            }
            let w = u32::try_from(source_width).map_err(io::Error::other)?;
            let h = u32::try_from(source_height).map_err(io::Error::other)?;
            Ok(CropMapping::compute(
                w,
                h,
                x,
                y,
                fraction.clamp(0.15, 0.85) as f32,
            ))
        })
        .transpose()?;
    let cropped = crop
        .map(|c| {
            CGImage::with_image_in_rect(
                Some(image),
                area(
                    f64::from(c.x0),
                    f64::from(c.y0),
                    f64::from(c.crop_w),
                    f64::from(c.crop_h),
                ),
            )
            .ok_or_else(|| io::Error::other("could not crop screenshot"))
        })
        .transpose()?;
    let image = cropped.as_deref().unwrap_or(image);
    let input_width = CGImage::width(Some(image));
    let input_height = CGImage::height(Some(image));
    let width = input_width.min(max_width.unwrap_or(768).clamp(1, 4096) as usize);
    let height = (input_height * width / input_width).max(1);
    let context = render(image, width, height)?;
    let data = CGBitmapContextGetData(Some(&context));
    if data.is_null() {
        return Err(io::Error::other("could not sample screenshot"));
    }
    let pixels = unsafe { std::slice::from_raw_parts(data.cast(), width * height * 4) };
    let dhash = perceptual_dhash::<4>(pixels, width, height);
    let output = CGBitmapContextCreateImage(Some(&context))
        .ok_or_else(|| io::Error::other("could not create screenshot image"))?;
    let png = CFMutableData::new(None, 0).ok_or_else(|| io::Error::other("no PNG buffer"))?;
    let destination =
        unsafe { CGImageDestination::with_data(&png, &CFString::from_str("public.png"), 1, None) }
            .ok_or_else(|| io::Error::other("could not create PNG encoder"))?;
    unsafe {
        destination.add_image(&output, None);
        if !destination.finalize() {
            return Err(io::Error::other("could not encode PNG"));
        }
    }
    Ok(CapturedFrame {
        width,
        height,
        source_width,
        source_height,
        crop,
        dhash,
        png_bytes: png.to_vec(),
    })
}

fn matches_frame(a: CGRect, b: CGRect) -> bool {
    [
        (a.origin.x, b.origin.x),
        (a.origin.y, b.origin.y),
        (a.size.width, b.size.width),
        (a.size.height, b.size.height),
    ]
    .into_iter()
    .all(|(a, b)| (a - b).abs() <= 1.0)
}

fn capture_async(
    pid: i32,
    bounds: CGRect,
    width: Option<u32>,
    zoom: Option<(u16, u16, f64)>,
    out: &mpsc::Sender<io::Result<CapturedFrame>>,
    content: &SCShareableContent,
) -> io::Result<()> {
    let windows = unsafe { content.windows() };
    let mut candidates = windows.to_vec().into_iter().filter(|window| unsafe {
        window.windowLayer() == 0
            && matches_frame(bounds, window.frame())
            && window
                .owningApplication()
                .is_some_and(|app| app.processID() == pid)
    });
    let window = candidates
        .next()
        .filter(|_| candidates.next().is_none())
        .ok_or_else(|| io::Error::other("could not uniquely match the focused window"))?;
    if NSProcessInfo::processInfo()
        .operatingSystemVersion()
        .majorVersion
        < 15
    {
        #[allow(deprecated)]
        if let Some(image) = objc2_core_graphics::CGWindowListCreateImage(
            unsafe { CGRectNull },
            CGWindowListOption::OptionIncludingWindow,
            unsafe { window.windowID() },
            CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::BestResolution,
        ) {
            let _ = out.send(encode(&image, width, zoom));
            return Ok(());
        }
    }
    let (filter, config) = unsafe {
        let filter =
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window);
        let config = SCStreamConfiguration::new();
        let scale = f64::from(filter.pointPixelScale());
        let size = filter.contentRect().size;
        config.setWidth((size.width * scale).round().clamp(1.0, 8192.0) as usize);
        config.setHeight((size.height * scale).round().clamp(1.0, 8192.0) as usize);
        config.setIgnoreShadowsSingleWindow(true);
        (filter, config)
    };
    let out = out.clone();
    let done = RcBlock::new(move |image: *mut CGImage, _error: *mut NSError| {
        let frame = unsafe { image.as_ref() }
            .ok_or_else(|| io::Error::other("ScreenCaptureKit did not produce an image"))
            .and_then(|image| encode(image, width, zoom));
        let _ = out.send(frame);
    });
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&done),
        );
    }
    Ok(())
}

pub fn request_access() -> bool {
    CGMainDisplayID() != 0 && (CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess())
}

pub fn capture_window(
    backend: &mut MacBackend,
    width: Option<u32>,
    zoom: Option<(u16, u16, f64)>,
) -> io::Result<CapturedFrame> {
    let bounds = backend
        .capture_bounds()
        .ok_or_else(|| io::Error::other("target window is not focused"))?;
    let pid = backend.pid();
    let image_name = backend.image_name().to_ascii_lowercase();
    let title = backend
        .focused_window_title()
        .ok_or_else(|| io::Error::other("target title unavailable"))?;
    let lower_title = title.to_ascii_lowercase();
    if [
        "password",
        "1password",
        "bitwarden",
        "keychain",
        "private browsing",
        "incognito",
        "sign in",
        "log in",
        "credentials",
        "payment",
        "checkout",
    ]
    .into_iter()
    .any(|word| image_name.contains(word) || lower_title.contains(word))
        || compuse_agent::is_payment_card_field(&title)
        || !backend.snapshot().is_ok_and(|snap| {
            !snap.elements.is_empty() && !snap.elements.iter().any(|el| el.is_password)
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "target is not eligible for visual capture",
        ));
    }
    if CGMainDisplayID() == 0 || !CGPreflightScreenCaptureAccess() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "grant Screen Recording access in System Settings > Privacy & Security",
        ));
    }
    let (tx, rx) = mpsc::channel();
    let ready = RcBlock::new(
        move |content: *mut SCShareableContent, _error: *mut NSError| {
            let result = unsafe { content.as_ref() }
                .ok_or_else(|| io::Error::other("no shareable windows"))
                .and_then(|content| capture_async(pid, bounds, width, zoom, &tx, content));
            if let Err(error) = result {
                let _ = tx.send(Err(error));
            }
        },
    );
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, true, &ready,
        );
    }
    let frame = rx
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| io::Error::other("window capture timed out"))??;
    if backend.capture_bounds() != Some(bounds)
        || backend.focused_window_title().as_deref() != Some(&title)
    {
        return Err(io::Error::other("target window changed during capture"));
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_preserves_native_4k_coordinates_at_edges() {
        assert_eq!(
            CropMapping::compute(3840, 2160, 1000, 0, 0.28),
            CropMapping {
                x0: 2765,
                y0: 0,
                crop_w: 1075,
                crop_h: 605,
                src_w: 3840,
                src_h: 2160
            }
        );
    }

    #[test]
    fn every_row_contributes_eight_difference_bits() {
        let mut sample = [0; 9 * 8 * 4];
        for (i, pixel) in sample.chunks_exact_mut(4).enumerate() {
            pixel[..3].fill(255 - ((i % 9) * 20) as u8);
        }
        assert_eq!(perceptual_dhash::<4>(&sample, 9, 8), u64::MAX);
        assert_eq!(perceptual_dhash::<4>(&[128; 9 * 8 * 4], 9, 8), 0);
    }
}
