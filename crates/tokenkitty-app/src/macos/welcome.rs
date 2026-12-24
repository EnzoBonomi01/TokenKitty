//! The first-run balloon over the cat's head. Same layout as on Windows, drawn with AppKit.
use super::canvas::{
    self, Handlers, Mouse, Panel, Weight, circle, fill, icon_path, paint, stroke, styled, text,
};
use crate::ui::palette;
use crate::welcome::{
    BUBBLE_W, ITEMS, Icon, Placement, SUBTITLE, TAIL_H, TITLE, WelcomeHit, bubble_placement,
    close_rect, got_it_rect, hit_test, name_it_rect, utf16_ranges,
};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSTextAlignment};
use objc2_foundation::{NSMutableAttributedString, NSRange};
use std::cell::{OnceCell, RefCell};
use tokenkitty_core::behavior::RectI;
use tokenkitty_core::breed::Rgba;

const TEXT_LEFT: f32 = 51.0;
const TEXT_W: f32 = 232.0;
const SUBTITLE_W: f32 = 254.0;

struct State {
    hover: Option<WelcomeHit>,
    /// Set while the balloon is on screen.
    placement: Option<Placement>,
    subtitle: Retained<NSMutableAttributedString>,
    /// Icon, text and top of each "como usar" row.
    items: Vec<(Icon, Retained<NSMutableAttributedString>, f32)>,
    bubble_h: i32,
}

thread_local! {
    static PANEL: OnceCell<Panel> = const { OnceCell::new() };
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_panel(f: impl FnOnce(&Panel)) {
    PANEL.with(|p| {
        if let Some(panel) = p.get() {
            f(panel);
        }
    });
}

pub fn create(mtm: MainThreadMarker) {
    let body = (12.0, Weight::Regular);
    let wrapped = |s: &str, c| styled(s, body, NSTextAlignment::Left, c, true);
    let subtitle = wrapped(SUBTITLE, palette::TEXT_MUTED);
    let mut y = 38.0 + canvas::measure(&subtitle, SUBTITLE_W).1 + 14.0;
    let mut items = Vec::new();
    for (icon, copy, key_phrases) in ITEMS {
        let copy_text = wrapped(copy, palette::TEXT_BODY);
        for (start, len) in utf16_ranges(copy, key_phrases) {
            paint(
                &copy_text,
                NSRange::new(start as usize, len as usize),
                (12.0, Weight::Semibold),
                palette::TEXT_PRIMARY,
            );
        }
        let height = canvas::measure(&copy_text, TEXT_W).1.max(24.0);
        items.push((icon, copy_text, y));
        y += height + 10.0;
    }
    STATE.set(Some(State {
        hover: None,
        placement: None,
        subtitle,
        items,
        bubble_h: (y - 10.0 + 14.0 + 32.0 + 17.0).ceil() as i32,
    }));
    PANEL.with(|p| {
        let panel =
            p.get_or_init(|| Panel::new(mtm, "TokenKitty", false, Handlers { draw, mouse }));
        panel.window.setHasShadow(true);
    });
}

pub fn follow_spaces(over_fullscreen: bool) {
    with_panel(|p| p.follow_spaces(over_fullscreen));
}

/// Shows (or moves) the balloon above the cat's head.
pub fn show(head_x: i32, cat_top: i32, work: RectI) {
    let moved = STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        let placement = bubble_placement(head_x, cat_top, s.bubble_h, work);
        (s.placement.replace(placement) != Some(placement)).then_some((placement, s.bubble_h))
    });
    if let Some((placement, bubble_h)) = moved {
        with_panel(|p| {
            p.place(placement.left, placement.top, BUBBLE_W, bubble_h + TAIL_H);
            p.redraw();
            p.window.orderFrontRegardless();
            p.window.invalidateShadow();
        });
    }
}

pub fn hide() {
    let was_visible = STATE.with_borrow_mut(|s| {
        s.as_mut().is_some_and(|s| {
            s.hover = None;
            s.placement.take().is_some()
        })
    });
    if was_visible {
        with_panel(|p| p.window.orderOut(None));
    }
}

fn mouse(kind: Mouse, x: f32, y: f32, _event: &NSEvent) {
    let hit = STATE.with_borrow(|s| {
        s.as_ref()
            .and_then(|s| hit_test(x as i32, y as i32, s.bubble_h))
    });
    let hover = match kind {
        Mouse::Move => hit,
        Mouse::Leave => None,
        Mouse::Up => {
            if let Some(hit) = hit {
                super::finish_welcome(hit == WelcomeHit::NameIt);
            }
            return;
        }
        Mouse::Down | Mouse::Drag | Mouse::Menu => return,
    };
    canvas::hand_cursor(hover.is_some());
    let changed = STATE.with_borrow_mut(|s| {
        s.as_mut()
            .is_some_and(|s| std::mem::replace(&mut s.hover, hover) != hover)
    });
    if changed {
        with_panel(Panel::redraw);
    }
}

fn draw() {
    STATE.with_borrow(|s| {
        if let Some((s, placement)) = s.as_ref().and_then(|s| Some((s, s.placement?))) {
            draw_balloon(s, placement.tail_x as f32);
        }
    });
}

fn draw_balloon(s: &State, tail_x: f32) {
    let left = NSTextAlignment::Left;
    let center = NSTextAlignment::Center;
    let bh = s.bubble_h as f32;
    let body = [0.0, 0.0, BUBBLE_W as f32, bh];
    fill(palette::SURFACE, body, 12.0);
    stroke(palette::BORDER, body, 12.0, 1.0);
    // The tail covers the border under it and continues the outline.
    let tip = (tail_x, bh + TAIL_H as f32 - 0.5);
    canvas::color(palette::SURFACE).set();
    canvas::path(&[(tail_x - 9.0, bh - 1.5), (tail_x + 9.0, bh - 1.5), tip]).fill();
    canvas::color(palette::BORDER).set();
    canvas::path(&[(tail_x - 9.0, bh - 0.5), tip, (tail_x + 9.0, bh - 0.5)]).stroke();

    text(
        TITLE,
        (14.0, Weight::Semibold),
        left,
        palette::TEXT_PRIMARY,
        [17.0, 15.0, 262.0, 36.0],
    );
    let hovered = |hit| s.hover == Some(hit);
    let close = close_rect().map(|v| v as f32);
    let close_color = if hovered(WelcomeHit::Close) {
        palette::TEXT_PRIMARY
    } else {
        palette::TEXT_MUTED
    };
    text(
        "\u{2715}",
        (13.0, Weight::Regular),
        center,
        close_color,
        [close[0], 15.5, close[2], 34.0],
    );
    canvas::draw_styled(&s.subtitle, [17.0, 37.0, 17.0 + SUBTITLE_W, bh]);
    for (icon, copy, y) in &s.items {
        draw_icon(*icon, 17.0, *y);
        canvas::draw_styled(copy, [TEXT_LEFT, y - 1.0, TEXT_LEFT + TEXT_W, bh]);
    }

    let button = |r: [i32; 4], label, weight, c, background| {
        let r = r.map(|v| v as f32);
        fill(background, r, 8.0);
        text(
            label,
            (12.0, weight),
            center,
            c,
            [r[0], r[1] + 7.5, r[2], r[3]],
        );
    };
    let name_it = if hovered(WelcomeHit::NameIt) {
        palette::CHIP_HOVER
    } else {
        palette::CHIP
    };
    button(
        name_it_rect(s.bubble_h),
        "Me dar um nome",
        Weight::Medium,
        palette::TEXT_BODY,
        name_it,
    );
    let got_it = if hovered(WelcomeHit::GotIt) {
        ACCENT_HOVER
    } else {
        palette::ACCENT
    };
    button(
        got_it_rect(s.bubble_h),
        "Entendi",
        Weight::Semibold,
        palette::WHITE,
        got_it,
    );
}

pub const ACCENT_HOVER: Rgba = Rgba::rgb(0x63, 0x9c, 0xff);

fn draw_icon(icon: Icon, x: f32, y: f32) {
    if icon == Icon::Pencil {
        circle(palette::ACCENT, x + 12.0, y + 12.0, 11.0);
        canvas::pencil(palette::WHITE, x + 6.5, y + 6.5, 11.0);
        return;
    }
    fill(palette::CHIP, [x, y, x + 24.0, y + 24.0], 6.0);
    let c = palette::TEXT_CHIP;
    let (ix, iy) = (x + 5.0, y + 5.0);
    let line = |points: &[(f32, f32)], closed| icon_path(c, points, closed, ix, iy, 12.0);
    match icon {
        Icon::Hover => line(&[(3.0, 2.0), (11.0, 6.6), (7.6, 7.5), (6.0, 11.0)], true),
        Icon::Tired => {
            line(&[(3.0, 4.0), (7.0, 4.0), (3.0, 9.0), (7.0, 9.0)], false);
            line(&[(8.5, 7.0), (11.5, 7.0), (8.5, 11.0), (11.5, 11.0)], false);
        }
        Icon::Pet => text(
            "\u{2661}",
            (13.0, Weight::Regular),
            NSTextAlignment::Center,
            c,
            [x, y + 3.0, x + 24.0, y + 22.0],
        ),
        Icon::RightClick => {
            stroke(c, [ix + 2.85, iy + 0.85, ix + 11.15, iy + 13.15], 4.15, 1.3);
            line(&[(7.0, 1.5), (7.0, 5.7), (10.5, 5.7)], false);
        }
        Icon::Pencil => {}
    }
}
