//! The limits popup over the cat. Same layout as the Windows popup, drawn with AppKit.
use super::canvas::{self, Handlers, Mouse, Panel, Weight, circle, fill, pixels, stroke, text};
use super::system;
use crate::collectors::now_unix_secs;
use crate::popup::{
    AVATAR, CARD_TOP, CONTENT_LEFT, DIVIDER_H, HEADER_H, Link, LinkHitRect, METRIC_GAP, METRIC_H,
    NOTE_H, POPUP_WIDTH, PROVIDER_HEADER_H, PopupCat, SECTION_GAP, cat_edit_hit,
    compute_popup_height, pixel_glyph, updated_text,
};
use crate::ui::palette;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSTextAlignment};
use std::cell::{OnceCell, RefCell};
use tokenkitty_core::sprite::FACE_SIZE;
use tokenkitty_core::usage::{BarTone, UsageSnapshot};

struct State {
    visible: bool,
    /// Shows the "Provedores" link (off in `--demo`, which has no provider setup).
    providers_link: bool,
    hovered_link: Option<Link>,
    hovered_cat: bool,
    links: Vec<LinkHitRect>,
    snapshot: UsageSnapshot,
    cat: PopupCat,
}

thread_local! {
    static PANEL: OnceCell<Panel> = const { OnceCell::new() };
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_panel<R>(f: impl FnOnce(&Panel) -> R) -> Option<R> {
    PANEL.with(|p| p.get().map(f))
}

pub fn create(mtm: MainThreadMarker, snapshot: UsageSnapshot, cat: PopupCat, providers_link: bool) {
    STATE.set(Some(State {
        visible: false,
        providers_link,
        hovered_link: None,
        hovered_cat: false,
        links: Vec::new(),
        snapshot,
        cat,
    }));
    PANEL.with(|p| {
        let panel = p
            .get_or_init(|| Panel::new(mtm, "TokenKitty Limites", false, Handlers { draw, mouse }));
        panel.window.setHasShadow(true);
    });
}

pub fn follow_spaces(over_fullscreen: bool) {
    with_panel(|p| p.follow_spaces(over_fullscreen));
}

pub fn is_visible() -> bool {
    STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.visible))
}

/// The popup may open under a pointer that is not moving, and AppKit sends no event for that.
pub fn is_under((x, y): (i32, i32)) -> bool {
    is_visible()
        && with_panel(Panel::origin).is_some_and(|(left, top)| {
            (left..left + POPUP_WIDTH).contains(&x) && (top..top + height()).contains(&y)
        })
}

pub fn height() -> i32 {
    STATE.with_borrow(|s| s.as_ref().map_or(0, |s| compute_popup_height(&s.snapshot)))
}

fn update(change: impl FnOnce(&mut State)) {
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            change(s);
        }
    });
    with_panel(Panel::redraw);
}

pub fn set_cat(cat: PopupCat) {
    update(|s| s.cat = cat);
}

pub fn set_snapshot(snapshot: UsageSnapshot) {
    update(|s| s.snapshot = snapshot);
}

pub fn show_at(x: i32, y: i32) {
    update(|s| s.visible = true);
    let height = height();
    with_panel(|p| {
        p.place(x, y, POPUP_WIDTH, height);
        p.window.orderFrontRegardless();
        p.window.invalidateShadow();
    });
}

pub fn hide() {
    if is_visible() {
        update(|s| {
            s.visible = false;
            s.hovered_link = None;
            s.hovered_cat = false;
        });
        with_panel(|p| p.window.orderOut(None));
    }
}

fn mouse(kind: Mouse, x: f32, y: f32, _event: &NSEvent) {
    match kind {
        Mouse::Move => {
            let changed = STATE.with_borrow_mut(|s| {
                let s = s.as_mut()?;
                let link = s.links.iter().find(|r| r.contains(x, y)).map(|r| r.action);
                let cat = cat_edit_hit(x, y);
                let changed = link != s.hovered_link || cat != s.hovered_cat;
                s.hovered_link = link;
                s.hovered_cat = cat;
                Some((changed, link.is_some() || cat))
            });
            if let Some((changed, hand)) = changed {
                canvas::hand_cursor(hand);
                if changed {
                    with_panel(Panel::redraw);
                }
            }
        }
        Mouse::Leave => {
            update(|s| {
                s.hovered_link = None;
                s.hovered_cat = false;
            });
            canvas::hand_cursor(false);
        }
        Mouse::Up => {
            let link = STATE.with_borrow(|s| {
                let links = &s.as_ref()?.links;
                links.iter().find(|r| r.contains(x, y)).map(|r| r.action)
            });
            match link {
                Some(Link::Dashboard(provider)) => system::open_url(provider.dashboard_url()),
                Some(Link::Providers) => super::open_setup(),
                None if cat_edit_hit(x, y) => super::open_editor(),
                None => {}
            }
        }
        Mouse::Down | Mouse::Drag | Mouse::Menu => {}
    }
}

const LEFT: NSTextAlignment = NSTextAlignment::Left;
const CENTER: NSTextAlignment = NSTextAlignment::Center;
const RIGHT: NSTextAlignment = NSTextAlignment::Right;

fn draw_wordmark(x: f32, y: f32) {
    const PX: f32 = 1.75;
    let mut left = x;
    for ch in "TOKENKITTY".chars() {
        let (rows, width) = pixel_glyph(ch);
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..width {
                if (bits >> (width - 1 - col)) & 1 != 0 {
                    let (px, py) = (left + col as f32 * PX, y + row as f32 * PX);
                    fill(palette::TEXT_PRIMARY, [px, py, px + PX, py + PX], 0.0);
                }
            }
        }
        left += (width as f32 + 1.4) * PX;
    }
}

fn draw() {
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            draw_state(s);
        }
    });
}

fn draw_state(s: &mut State) {
    let regular = |size| (size, Weight::Regular);
    let medium = |size| (size, Weight::Medium);
    let semibold = |size| (size, Weight::Semibold);
    let (left, right) = (CONTENT_LEFT, POPUP_WIDTH as f32 - CONTENT_LEFT);
    let frame = [
        0.0,
        0.0,
        POPUP_WIDTH as f32,
        compute_popup_height(&s.snapshot) as f32,
    ];
    fill(palette::SURFACE, frame, 12.0);
    stroke(palette::BORDER, frame, 12.0, 1.0);
    s.links.clear();
    let mut y = CONTENT_LEFT;

    draw_wordmark(left, y + 3.0);
    let mut time_right = right;
    if s.providers_link {
        let link = LinkHitRect {
            action: Link::Providers,
            left: right - 70.0,
            top: y - 4.0,
            right: right + 2.0,
            bottom: y + 20.0,
        };
        s.links.push(link);
        let color = if s.hovered_link == Some(link.action) {
            palette::TEXT_PRIMARY
        } else {
            palette::TEXT_CHIP
        };
        let at = [link.left, y, right, y + 18.0];
        text("Provedores", semibold(12.0), RIGHT, color, at);
        time_right -= 74.0;
    }
    text(
        &updated_text(&s.snapshot, now_unix_secs()),
        regular(11.0),
        RIGHT,
        palette::TEXT_MUTED,
        [left + 80.0, y + 2.0, time_right, y + 18.0],
    );

    // Cat card: face at 2x with the pencil badge, name, coat and mood.
    let card = y + CARD_TOP;
    let tile = [left, card, left + AVATAR, card + AVATAR];
    let tile_color = if s.hovered_cat {
        palette::CHIP_HOVER
    } else {
        palette::CHIP
    };
    fill(tile_color, tile, 12.0);
    pixels(&s.cat.face, FACE_SIZE, left + 4.0, card + 4.0, 2.0);
    if s.hovered_cat {
        stroke(palette::ACCENT, tile, 12.0, 2.0);
    }
    let (badge_x, badge_y) = (left + AVATAR - 3.0, card + 3.0);
    circle(palette::SURFACE, badge_x, badge_y, 13.0);
    circle(palette::ACCENT, badge_x, badge_y, 11.0);
    canvas::pencil(palette::WHITE, badge_x - 5.5, badge_y - 5.5, 11.0);

    let text_left = left + AVATAR + 12.0;
    text(
        &s.cat.name,
        semibold(16.0),
        LEFT,
        palette::TEXT_PRIMARY,
        [text_left, card + 2.0, right, card + 24.0],
    );
    text(
        &s.cat.subtitle,
        regular(12.0),
        LEFT,
        palette::TEXT_MUTED,
        [text_left, card + 25.5, right, card + 42.0],
    );
    let mood = s.snapshot.tiredness().dot_color();
    circle(mood, text_left + 3.5, card + 52.0, 3.5);
    text(
        &s.snapshot.summary_line(),
        regular(12.0),
        LEFT,
        palette::TEXT_BODY,
        [text_left + 13.0, card + 43.5, right, card + 61.0],
    );
    y += HEADER_H;

    for usage in &s.snapshot.providers {
        y += SECTION_GAP;
        fill(palette::CHIP, [left, y, right, y + DIVIDER_H], 0.0);
        y += DIVIDER_H + SECTION_GAP;

        let name = usage.provider.label();
        text(
            name,
            semibold(14.0),
            LEFT,
            palette::TEXT_PRIMARY,
            [left, y - 2.0, right, y + 18.0],
        );
        if let Some(plan) = &usage.plan {
            let pill_left = left + canvas::text_width(name, semibold(14.0)) + 8.0;
            let pill_right = pill_left + (canvas::text_width(plan, medium(11.0)) + 12.0).max(30.0);
            fill(palette::CHIP, [pill_left, y, pill_right, y + 17.0], 4.0);
            text(
                plan,
                medium(11.0),
                CENTER,
                palette::TEXT_CHIP,
                [pill_left, y + 1.0, pill_right, y + 17.0],
            );
        }
        let link = LinkHitRect {
            action: Link::Dashboard(usage.provider),
            left: right - 54.0,
            top: y - 2.0,
            right: right + 2.0,
            bottom: y + 18.0,
        };
        s.links.push(link);
        let color = if s.hovered_link == Some(link.action) {
            palette::TEXT_PRIMARY
        } else {
            palette::TEXT_MUTED
        };
        let at = [link.left, y, right, y + 17.0];
        text("Abrir \u{2197}", regular(12.0), RIGHT, color, at);
        y += PROVIDER_HEADER_H;

        if usage.status_note.is_some() || usage.metrics.is_empty() {
            y += METRIC_GAP;
            text(
                usage
                    .status_note
                    .as_deref()
                    .unwrap_or("Sem dados disponíveis"),
                regular(12.0),
                LEFT,
                palette::TEXT_MUTED,
                [left, y, right, y + NOTE_H],
            );
            y += NOTE_H;
        }
        for metric in &usage.metrics {
            y += METRIC_GAP;
            let reset_right = right - 42.0;
            let reset_width = canvas::text_width(&metric.reset_display, regular(12.0));
            text(
                &metric.label,
                medium(13.0),
                LEFT,
                palette::TEXT_BODY,
                [left, y - 1.0, reset_right - reset_width - 8.0, y + 16.0],
            );
            text(
                &metric.reset_display,
                regular(12.0),
                RIGHT,
                palette::TEXT_MUTED,
                [left, y, reset_right, y + 16.0],
            );
            let percent_color = if metric.tone() == BarTone::Critical {
                palette::DANGER
            } else {
                palette::TEXT_BODY
            };
            text(
                &format!("{}%", metric.rounded_percent(usage.provider)),
                semibold(12.0),
                RIGHT,
                percent_color,
                [right - 40.0, y, right, y + 16.0],
            );
            let bar = y + 23.0;
            fill(palette::BORDER, [left, bar, right, bar + 5.0], 2.5);
            let used = (right - left) * (metric.used_percent / 100.0).clamp(0.0, 1.0);
            if used > 0.5 {
                let filled = [left, bar, left + used.max(5.0), bar + 5.0];
                fill(metric.tone().color(), filled, 2.5);
            }
            y += METRIC_H;
        }
    }
}
