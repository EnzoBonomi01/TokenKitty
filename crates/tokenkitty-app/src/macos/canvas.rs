//! Floating windows and drawing for the cat, its popup, the welcome balloon and the editor.
//! Boxes are `[left, top, right, bottom]` in points, like the layout the two platforms share.
use super::system;
use crate::ui::{PENCIL_LINE, PENCIL_OUTLINE};
use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua,
    NSAttributedStringNSExtendedStringDrawing, NSBackingStoreType, NSBezierPath, NSBitmapImageRep,
    NSColor, NSColorSpace, NSCompositingOperation, NSCursor, NSDeviceRGBColorSpace, NSEvent,
    NSFloatingWindowLevel, NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSForegroundColorAttributeName, NSGraphicsContext, NSImageInterpolation,
    NSLineBreakMode, NSMutableParagraphStyle, NSPanel, NSParagraphStyleAttributeName, NSRectFill,
    NSStringDrawingOptions, NSTextAlignment, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{
    NSAttributedString, NSMutableAttributedString, NSPoint, NSRange, NSRect, NSSize, NSString,
};
use tokenkitty_core::breed::Rgba;

pub type Rect = [f32; 4];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouse {
    Move,
    Leave,
    Down,
    Drag,
    Up,
    Menu,
}

/// What a window draws and how it answers the mouse, in its own top-left coordinates.
pub struct Handlers {
    pub draw: fn(),
    pub mouse: fn(Mouse, f32, f32, &NSEvent),
}

define_class!(
    // SAFETY: these methods keep NSView's contracts, and Canvas does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Handlers]
    pub struct Canvas;

    impl Canvas {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        // One click acts even while another app is in front.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            NSColor::clearColor().set();
            NSRectFill(self.bounds());
            (self.ivars().draw)();
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.send(Mouse::Move, event);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, event: &NSEvent) {
            self.send(Mouse::Leave, event);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.send(Mouse::Down, event);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.send(Mouse::Drag, event);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.send(Mouse::Up, event);
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.send(Mouse::Menu, event);
        }
    }
);

impl Canvas {
    pub fn new(mtm: MainThreadMarker, frame: NSRect, handlers: Handlers) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(handlers);
        // SAFETY: NSView's designated initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the view owns the area and outlives it.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(&this),
                None,
            )
        };
        this.addTrackingArea(&area);
        this
    }

    fn send(&self, kind: Mouse, event: &NSEvent) {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        (self.ivars().mouse)(kind, p.x as f32, p.y as f32, event);
    }
}

define_class!(
    // SAFETY: NSPanel allows overriding canBecomeKeyWindow, and FloatingPanel has no Drop.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[ivars = bool]
    pub struct FloatingPanel;

    impl FloatingPanel {
        // A borderless panel refuses the keyboard unless it says otherwise.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            *self.ivars()
        }
    }
);

/// A borderless window above the other apps that never makes TokenKitty the active app.
pub struct Panel {
    pub window: Retained<FloatingPanel>,
    pub canvas: Retained<Canvas>,
}

impl Panel {
    pub fn new(mtm: MainThreadMarker, title: &str, keyboard: bool, handlers: Handlers) -> Self {
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(64.0, 64.0));
        let this = FloatingPanel::alloc(mtm).set_ivars(keyboard);
        // SAFETY: NSPanel's designated initializer.
        let window: Retained<FloatingPanel> = unsafe {
            msg_send![
                super(this),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        let canvas = Canvas::new(mtm, frame, handlers);
        // SAFETY: the panel is kept in a static for the whole run, so nothing releases it twice.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(title));
        window.setContentView(Some(&canvas));
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setLevel(NSFloatingWindowLevel);
        window.setHidesOnDeactivate(false);
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setAppearance(dark().as_deref());
        Self { window, canvas }
    }

    /// Follows the user across desktops. Full screen apps are left alone unless `over_fullscreen`.
    pub fn follow_spaces(&self, over_fullscreen: bool) {
        let mut behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle;
        if over_fullscreen {
            behavior |= NSWindowCollectionBehavior::FullScreenAuxiliary;
        }
        self.window.setCollectionBehavior(behavior);
    }

    /// Moves the window, with `(x, y)` counted from the top-left corner of the main screen.
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        let bottom = system::main_screen_height(self.window.mtm()) - f64::from(y + height);
        self.window.setFrame_display(
            NSRect::new(
                NSPoint::new(x.into(), bottom),
                NSSize::new(width.into(), height.into()),
            ),
            false,
        );
    }

    /// Top-left corner, as `place` takes it.
    pub fn origin(&self) -> (i32, i32) {
        let frame = self.window.frame();
        let top = system::main_screen_height(self.window.mtm()) - frame.origin.y;
        (
            frame.origin.x.round() as i32,
            (top - frame.size.height).round() as i32,
        )
    }

    pub fn redraw(&self) {
        self.canvas.setNeedsDisplay(true);
    }
}

pub fn dark() -> Option<Retained<NSAppearance>> {
    // SAFETY: an AppKit constant that is never null.
    NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua })
}

pub fn hand_cursor(hand: bool) {
    if hand {
        NSCursor::pointingHandCursor().set();
    } else {
        NSCursor::arrowCursor().set();
    }
}

pub fn color(c: Rgba) -> Retained<NSColor> {
    let part = |v: u8| f64::from(v) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(part(c.r), part(c.g), part(c.b), part(c.a))
}

pub fn ns_rect(r: Rect) -> NSRect {
    let [left, top, right, bottom] = r.map(f64::from);
    NSRect::new(
        NSPoint::new(left, top),
        NSSize::new(right - left, bottom - top),
    )
}

fn point((x, y): (f32, f32)) -> NSPoint {
    NSPoint::new(x.into(), y.into())
}

pub fn fill(c: Rgba, r: Rect, radius: f32) {
    color(c).set();
    let radius = radius.into();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(ns_rect(r), radius, radius).fill();
}

/// Outlines `r` from the inside.
pub fn stroke(c: Rgba, r: Rect, radius: f32, width: f32) {
    let inset = width / 2.0;
    let r = [r[0] + inset, r[1] + inset, r[2] - inset, r[3] - inset];
    let radius = (radius - inset).into();
    let path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(ns_rect(r), radius, radius);
    path.setLineWidth(width.into());
    color(c).set();
    path.stroke();
}

pub fn circle(c: Rgba, x: f32, y: f32, radius: f32) {
    fill(c, [x - radius, y - radius, x + radius, y + radius], radius);
}

pub fn path(points: &[(f32, f32)]) -> Retained<NSBezierPath> {
    let path = NSBezierPath::bezierPath();
    for (i, &p) in points.iter().enumerate() {
        if i == 0 {
            path.moveToPoint(point(p));
        } else {
            path.lineToPoint(point(p));
        }
    }
    path
}

/// Strokes a polyline given in a 12x12 icon grid, scaled to `size` at `(x, y)`.
pub fn icon_path(c: Rgba, points: &[(f32, f32)], closed: bool, x: f32, y: f32, size: f32) {
    let k = size / 12.0;
    let scaled: Vec<_> = points.iter().map(|p| (x + p.0 * k, y + p.1 * k)).collect();
    let path = path(&scaled);
    if closed {
        path.closePath();
    }
    path.setLineWidth((1.3 * k).into());
    color(c).set();
    path.stroke();
}

pub fn pencil(c: Rgba, x: f32, y: f32, size: f32) {
    icon_path(c, &PENCIL_OUTLINE, true, x, y, size);
    icon_path(c, &PENCIL_LINE, false, x, y, size);
}

/// Row-major pixel art as an sRGB bitmap.
pub fn bitmap(pixels: &[Rgba], width: usize) -> Option<Retained<NSBitmapImageRep>> {
    let height = pixels.len() / width;
    let bytes: Vec<u8> = pixels[..width * height]
        .iter()
        .flat_map(|p| {
            let [b, g, r, a] = p.to_premultiplied_bgra();
            [r, g, b, a]
        })
        .collect();
    // SAFETY: with null planes AppKit allocates `4 * width * height` bytes, exactly `bytes.len()`.
    unsafe {
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            width as isize,
            height as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            4 * width as isize,
            32,
        )?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), rep.bitmapData(), bytes.len());
        rep.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())
    }
}

/// Draws pixel art with `scale` points per pixel and hard edges.
pub fn pixels(pixels: &[Rgba], width: usize, x: f32, y: f32, scale: f32) {
    let Some((rep, context)) = bitmap(pixels, width).zip(NSGraphicsContext::currentContext())
    else {
        return;
    };
    let (w, h) = (width as f32, (pixels.len() / width) as f32);
    context.setImageInterpolation(NSImageInterpolation::None);
    // SAFETY: plain values, and no hints to have the wrong type.
    unsafe {
        rep.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            ns_rect([x, y, x + w * scale, y + h * scale]),
            NSRect::ZERO,
            NSCompositingOperation::SourceOver,
            1.0,
            true,
            None,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
}

pub type Font = (f32, Weight);

pub fn font((size, weight): Font) -> Retained<NSFont> {
    // SAFETY: AppKit constants.
    let weight = unsafe {
        match weight {
            Weight::Regular => NSFontWeightRegular,
            Weight::Medium => NSFontWeightMedium,
            Weight::Semibold => NSFontWeightSemibold,
        }
    };
    NSFont::systemFontOfSize_weight(size.into(), weight)
}

/// Text that wraps, or that ends with "…" when a single line does not fit.
pub fn styled(
    text: &str,
    face: Font,
    align: NSTextAlignment,
    c: Rgba,
    wrap: bool,
) -> Retained<NSMutableAttributedString> {
    let style = NSMutableParagraphStyle::new();
    // The line box of Segoe UI, which the shared layout was drawn with.
    let line = f64::from(face.0 * 1.33);
    style.setMinimumLineHeight(line);
    style.setMaximumLineHeight(line);
    style.setAlignment(align);
    style.setLineBreakMode(if wrap {
        NSLineBreakMode::ByWordWrapping
    } else {
        NSLineBreakMode::ByTruncatingTail
    });
    let styled = NSMutableAttributedString::from_nsstring(&NSString::from_str(text));
    let all = NSRange::new(0, styled.length());
    // SAFETY: the attribute has the type that its name asks for, and the range is the whole text.
    unsafe { styled.addAttribute_value_range(NSParagraphStyleAttributeName, &style, all) };
    paint(&styled, all, face, c);
    styled
}

/// Sets the font and color of one part of `text`.
pub fn paint(text: &NSMutableAttributedString, range: NSRange, face: Font, c: Rgba) {
    // SAFETY: both values have the type that their attribute asks for.
    unsafe {
        text.addAttribute_value_range(NSFontAttributeName, &font(face), range);
        text.addAttribute_value_range(NSForegroundColorAttributeName, &color(c), range);
    }
}

/// Width and height of `text` wrapped at `width`, in whole points.
pub fn measure(text: &NSAttributedString, width: f32) -> (f32, f32) {
    let size = text
        .boundingRectWithSize_options_context(
            NSSize::new(width.into(), 10_000.0),
            NSStringDrawingOptions::UsesLineFragmentOrigin,
            None,
        )
        .size;
    (size.width.ceil() as f32, size.height.ceil() as f32)
}

pub fn text_width(text: &str, face: Font) -> f32 {
    measure(
        &styled(text, face, NSTextAlignment::Left, Rgba::TRANSPARENT, false),
        10_000.0,
    )
    .0
}

pub fn draw_styled(text: &NSAttributedString, r: Rect) {
    text.drawWithRect_options_context(
        ns_rect(r),
        NSStringDrawingOptions::UsesLineFragmentOrigin,
        None,
    );
}

/// Draws one line of text from the top of `r`.
pub fn text(text: &str, face: Font, align: NSTextAlignment, c: Rgba, r: Rect) {
    let bottom = r[3].max(r[1] + face.0 * 2.0);
    draw_styled(
        &styled(text, face, align, c, false),
        [r[0], r[1], r[2], bottom],
    );
}
