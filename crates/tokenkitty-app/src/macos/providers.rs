//! The provider setup window: a normal window with system controls, because a login needs focus.
use super::canvas::{self, Canvas, Handlers, Weight};
use super::system;
use crate::monitor::Page;
use crate::provider_page::{BACK, CONNECT, CONTINUE, PageText, Row, STOP, page_text, row};
use crate::ui::palette;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, MainThreadOnly, sel};
use objc2_app_kit::{
    NSAppearanceCustomization, NSBackingStoreType, NSButton, NSColor, NSControl, NSControlSize,
    NSPanel, NSTextField, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, ns_string};
use std::cell::OnceCell;
use tokenkitty_core::breed::Rgba;
use tokenkitty_core::config::Providers;
use tokenkitty_core::usage::{Provider, UsageSnapshot};

const WIDTH: f64 = 394.0;
const LIST_HEIGHT: f64 = 302.0;
const PAGE_HEIGHT: f64 = 202.0;

struct RowControls {
    name: Retained<NSTextField>,
    status: Retained<NSTextField>,
    action: Retained<NSButton>,
    toggle: Retained<NSButton>,
}

struct Window {
    panel: Retained<NSPanel>,
    title: Retained<NSTextField>,
    note: Retained<NSTextField>,
    rows: [RowControls; 3],
    primary: Retained<NSButton>,
    secondary: Retained<NSButton>,
}

thread_local! {
    static WINDOW: OnceCell<Window> = const { OnceCell::new() };
}

fn with_window<R>(f: impl FnOnce(&Window) -> R) -> Option<R> {
    WINDOW.with(|w| w.get().map(f))
}

pub fn create(delegate: &super::Delegate) {
    let mtm = delegate.mtm();
    let frame = |[x, y, w, h]: [f64; 4]| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    let content = Canvas::new(
        mtm,
        frame([0.0, 0.0, WIDTH, LIST_HEIGHT]),
        Handlers {
            draw: || {},
            mouse: |_, _, _, _| {},
        },
    );
    let add = |control: &NSControl, at| {
        control.setFrame(frame(at));
        content.addSubview(control);
    };
    let label = |at, size, weight, c: Rgba| {
        let label = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
        label.setSelectable(false);
        label.setFont(Some(&canvas::font((size, weight))));
        label.setTextColor(Some(&canvas::color(c)));
        add(&label, at);
        label
    };
    let button = |id: u32, at| {
        // SAFETY: the app delegate answers `setupAction:` and lives as long as the app.
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!(""),
                Some(delegate.as_super().as_ref()),
                Some(sel!(setupAction:)),
                mtm,
            )
        };
        button.setTag(id as isize);
        button.setControlSize(NSControlSize::Large);
        add(&button, at);
        button
    };

    let window = Window {
        title: label(
            [20.0, 17.0, 354.0, 30.0],
            19.0,
            Weight::Semibold,
            palette::TEXT_PRIMARY,
        ),
        note: label(
            [20.0, 54.0, 354.0, 74.0],
            13.0,
            Weight::Regular,
            palette::TEXT_CHIP,
        ),
        rows: [0, 1, 2].map(|i| {
            let y = 113.0 + 60.0 * f64::from(i);
            RowControls {
                name: label(
                    [20.0, y, 140.0, 20.0],
                    14.0,
                    Weight::Semibold,
                    palette::TEXT_PRIMARY,
                ),
                status: label(
                    [20.0, y + 20.0, 136.0, 18.0],
                    12.0,
                    Weight::Regular,
                    palette::TEXT_CHIP,
                ),
                action: button(CONNECT + i, [153.0, y, 110.0, 34.0]),
                toggle: button(STOP + i, [264.0, y, 114.0, 34.0]),
            }
        }),
        primary: button(CONTINUE, [162.0, 142.0, 216.0, 40.0]),
        secondary: button(BACK, [16.0, 142.0, 140.0, 40.0]),
        panel: NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame([0.0, 0.0, WIDTH, LIST_HEIGHT]),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
            NSBackingStoreType::Buffered,
            true,
        ),
    };
    window.primary.setKeyEquivalent(ns_string!("\r"));
    window.secondary.setKeyEquivalent(ns_string!("\u{1b}"));
    let panel = &window.panel;
    // SAFETY: the panel is kept in a static for the whole run, so nothing releases it twice.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setTitle(ns_string!("TokenKitty · Provedores"));
    panel.setContentView(Some(&content));
    panel.setHidesOnDeactivate(false);
    panel.setAppearance(canvas::dark().as_deref());
    panel.setBackgroundColor(Some(&canvas::color(palette::SURFACE)));
    panel.setCollectionBehavior(NSWindowCollectionBehavior::MoveToActiveSpace);
    panel.setDelegate(Some(ProtocolObject::from_ref(delegate)));
    panel.center();
    WINDOW.with(|w| {
        let _ = w.set(window);
    });
}

pub fn is_visible() -> bool {
    with_window(|w| w.panel.isVisible()).unwrap_or(false)
}

pub fn show() {
    with_window(|w| {
        system::activate(w.panel.mtm());
        w.panel.makeKeyAndOrderFront(None);
        w.panel.orderFrontRegardless();
    });
}

pub fn hide() {
    with_window(|w| w.panel.orderOut(None));
}

/// An empty text hides its control.
fn set_label(label: &NSTextField, text: &str) {
    label.setStringValue(&NSString::from_str(text));
    label.setHidden(text.is_empty());
}

fn set_button(button: &NSButton, text: &str) {
    button.setTitle(&NSString::from_str(text));
    button.setHidden(text.is_empty());
    let accent = (text == "Conectar").then(NSColor::controlAccentColor);
    button.setBezelColor(accent.as_deref());
}

pub fn render(
    providers: Providers,
    snapshot: &UsageSnapshot,
    page: &Page,
    refreshing: [bool; 3],
    progress: Option<&str>,
) {
    let list = matches!(page, Page::List);
    let PageText {
        title,
        note,
        primary,
        secondary,
    } = page_text(page, progress);
    with_window(|w| {
        for (i, p) in Provider::ALL.into_iter().enumerate() {
            let row = if list {
                row(p, providers, snapshot, refreshing[i])
            } else {
                Row::default()
            };
            set_label(&w.rows[i].name, row.name);
            set_label(&w.rows[i].status, row.status);
            set_button(&w.rows[i].action, row.action);
            set_button(&w.rows[i].toggle, row.toggle);
        }
        set_label(&w.title, &title);
        set_label(&w.note, note);
        set_button(&w.primary, primary);
        set_button(&w.secondary, secondary);

        // The title bar stays where it is while the page below it changes height.
        let height = if list { LIST_HEIGHT } else { PAGE_HEIGHT };
        let old = w.panel.frame();
        let content = NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, height));
        let size = w.panel.frameRectForContentRect(content).size;
        let origin = NSPoint::new(old.origin.x, old.origin.y + old.size.height - size.height);
        w.panel.setFrame_display(NSRect::new(origin, size), true);
    });
}
