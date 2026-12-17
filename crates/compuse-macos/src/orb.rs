#![allow(unsafe_code)]

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSBezierPath, NSColor, NSPanel, NSView, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

const SIDE: f64 = 88.;

fn radius(rms: f32) -> f64 {
    let level = if rms.is_finite() {
        f64::from(rms).clamp(0., 0.25)
    } else {
        0.
    };
    14. + 17. * (level / 0.25).sqrt()
}

fn circle(radius: f64, rgba: (f64, f64, f64, f64)) {
    NSColor::colorWithSRGBRed_green_blue_alpha(rgba.0, rgba.1, rgba.2, rgba.3).setFill();
    NSBezierPath::bezierPathWithOvalInRect(NSRect::new(
        NSPoint::new(SIDE * 0.5 - radius, SIDE * 0.5 - radius),
        NSSize::new(radius * 2., radius * 2.),
    ))
    .fill();
}

define_class!(
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<f32>]
    struct OrbView;

    impl OrbView {
        #[unsafe(method(drawRect:))]
        fn draw(&self, _dirty: NSRect) {
            let radius = radius(self.ivars().get());
            circle(radius + 10., (0.1, 0.42, 0.9, 0.30));
            circle(radius + 4., (0.10, 0.58, 0.92, 0.75));
            circle(radius, (0.25, 0.86, 0.97, 0.98));
            circle(radius * 0.35, (0.76, 0.96, 1., 0.84));
        }
    }
);

pub(crate) struct VoiceOrb {
    panel: Retained<NSPanel>,
    view: Retained<OrbView>,
}

impl VoiceOrb {
    pub(crate) fn new(mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(SIDE, SIDE));
        let view = OrbView::alloc(mtm).set_ivars(Cell::new(0.));
        let view: Retained<OrbView> = unsafe { msg_send![super(view), initWithFrame: frame] };
        let panel = unsafe {
            let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                frame,
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            );
            panel.setReleasedWhenClosed(false);
            panel
        };
        panel.setContentView(Some(&view));
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setFloatingPanel(true);
        panel.setHidesOnDeactivate(false);
        panel.setIgnoresMouseEvents(true);
        Self { panel, view }
    }

    pub(crate) fn show(&self, drawer: &NSPanel) {
        let frame = drawer.frame();
        self.set_level(0.);
        self.panel.setFrameOrigin(NSPoint::new(
            frame.origin.x + (frame.size.width - SIDE) / 2.,
            frame.origin.y + frame.size.height + 8.,
        ));
        self.panel.orderFrontRegardless();
    }

    pub(crate) fn hide(&self) {
        self.panel.orderOut(None);
    }

    pub(crate) fn set_level(&self, rms: f32) {
        self.view.ivars().set(rms);
        self.view.setNeedsDisplay(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orb_radius_tracks_rms_and_clamps_invalid_input() {
        assert!(radius(0.) < radius(0.03));
        assert!(radius(0.03) < radius(0.16));
        assert_eq!(radius(2.), radius(0.25));
        assert_eq!(radius(f32::NAN), radius(0.));
    }
}
