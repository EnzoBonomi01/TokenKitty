//! What the Windows and macOS apps share about the pet, free of any window system.
use crate::popup::PopupCat;
use tokenkitty_core::breed::CatCoat;
use tokenkitty_core::config::AppConfig;
use tokenkitty_core::sprite::{SpriteFrame, SpriteId, scruff_anchor};
use tokenkitty_core::usage::UsageSnapshot;

/// Pure rectangle helper used to detect apps whose window covers the whole screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    pub const fn covers(self, monitor: Self) -> bool {
        self.left <= monitor.left
            && self.top <= monitor.top
            && self.right >= monitor.right
            && self.bottom >= monitor.bottom
    }
}

/// Pure fullscreen visibility policy shared between startup and foreground reconciliation.
pub const fn should_hide_for_fullscreen(
    demo_mode: bool,
    hide_on_fullscreen: bool,
    foreground_is_fullscreen: bool,
) -> bool {
    !demo_mode && hide_on_fullscreen && foreground_is_fullscreen
}

/// Pure popup display gate: never show the topmost popup while the pet is hidden for fullscreen.
pub const fn can_show_popup(hidden_for_fullscreen: bool) -> bool {
    !hidden_for_fullscreen
}

/// Computes the cat window's `(x, y)` so the cursor holds the cat directly by its scruff (cangote),
/// mirroring the anchor when the sprite faces left.
pub const fn scruff_anchored_origin(
    cursor_x: i32,
    cursor_y: i32,
    flip_horizontal: bool,
) -> (i32, i32) {
    let (ax, ay) = scruff_anchor(flip_horizontal);
    (cursor_x - ax, cursor_y - ay)
}

/// Pixels that count as "on the cat": its frame, plus the standing pose while it sits.
pub fn hit_area(
    frame: &SpriteFrame,
    coat: CatCoat,
    sprite_id: SpriteId,
    flip: bool,
) -> SpriteFrame {
    let standing = sprite_id.standing_pose();
    if standing == sprite_id {
        frame.clone()
    } else {
        frame.over(&SpriteFrame::render(coat, standing, flip))
    }
}

pub fn popup_cat(config: &AppConfig) -> PopupCat {
    let coat = config.coat();
    PopupCat {
        name: config.display_name(),
        subtitle: coat.label().to_string(),
        face: SpriteFrame::face_pixels(coat),
    }
}

pub fn tray_tooltip(config: &AppConfig, snapshot: &UsageSnapshot) -> String {
    format!("{} — {}", config.display_name(), snapshot.summary_line())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borderless_fullscreen_rect_covers_monitor() {
        let monitor = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let borderless = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let maximized_with_taskbar = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };

        assert!(borderless.covers(monitor));
        assert!(!maximized_with_taskbar.covers(monitor));
    }

    #[test]
    fn fullscreen_policy_honors_preference_and_gates_popup() {
        // S4: launching in fullscreen with preference disabled must NOT hide the pet.
        assert!(!should_hide_for_fullscreen(false, false, true));
        // Preference enabled + fullscreen -> hide pet and block popup (S5).
        let hidden = should_hide_for_fullscreen(false, true, true);
        assert!(hidden);
        assert!(!can_show_popup(hidden));
        // Demo mode never hides.
        assert!(!should_hide_for_fullscreen(true, true, true));
    }

    #[test]
    fn scruff_anchor_positions_cursor_on_neck_both_directions() {
        // S6: dragging anchors neck directly at cursor and mirrors when facing left.
        assert_eq!(scruff_anchored_origin(500, 400, false), (471, 373));
        assert_eq!(scruff_anchored_origin(500, 400, true), (466, 373));
    }
}
