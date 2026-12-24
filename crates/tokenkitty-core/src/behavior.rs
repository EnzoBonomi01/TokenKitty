use crate::sprite::{SPRITE_SIZE, SpriteId};
use crate::usage::TirednessLevel;

/// High-level interactive/animation state of the desktop cat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatState {
    Walking,
    Idle,
    /// Sits still while the pointer rests on the cat or its popup.
    Sitting,
    Petted,
    HeldByScruff,
    Falling,
    Sleeping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    Left,
    Right,
}

/// Horizontal walking rail anchored directly on top of the Windows taskbar or the macOS Dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskbarRail {
    pub left: i32,
    pub right: i32,
    /// Top Y coordinate of what the cat stands on, in virtual screen coordinates.
    pub taskbar_top: i32,
}

impl TaskbarRail {
    pub const fn cat_y(self) -> i32 {
        self.taskbar_top - SPRITE_SIZE as i32
    }

    pub fn clamp_x(self, x: i32) -> i32 {
        let max_x = (self.right - SPRITE_SIZE as i32).max(self.left);
        x.clamp(self.left, max_x)
    }
}

/// Screen rectangle helper shared by popup placement and monitor clamping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }
}

/// The rail under a cat at `cat_x` on macOS. The Dock only takes the middle of the screen, so the
/// cat walks on top of it, or on the bottom edge of the screen when it was dropped beside it.
/// `area` is the screen without the menu bar, down to its bottom edge.
pub fn dock_rail(cat_x: i32, dock: Option<RectI>, area: RectI) -> TaskbarRail {
    const CAT_W: i32 = SPRITE_SIZE as i32;
    let floor = |left, right| TaskbarRail {
        left,
        right,
        taskbar_top: area.bottom,
    };
    let Some(dock) = dock else {
        return floor(area.left, area.right);
    };
    let center = cat_x + CAT_W / 2;
    if center < dock.left && dock.left - area.left >= CAT_W {
        floor(area.left, dock.left)
    } else if center >= dock.right && area.right - dock.right >= CAT_W {
        floor(dock.right, area.right)
    } else {
        TaskbarRail {
            left: dock.left,
            right: dock.right,
            taskbar_top: dock.top,
        }
    }
}

/// Computes the popup `(x, y)` centered above the cat with Figma's 10px gap, clamped to work area.
pub fn compute_popup_origin(
    cat_x: i32,
    cat_y: i32,
    popup_w: i32,
    popup_h: i32,
    work_area: RectI,
) -> (i32, i32) {
    const GAP: i32 = 10;
    const MARGIN: i32 = 8;

    let cat_center_x = cat_x + (SPRITE_SIZE as i32 / 2);
    let desired_x = cat_center_x - popup_w / 2;
    let max_x = (work_area.right - popup_w - MARGIN).max(work_area.left + MARGIN);
    let x = desired_x.clamp(work_area.left + MARGIN, max_x);

    let above_y = cat_y - GAP - popup_h;
    let y = if above_y >= work_area.top + MARGIN {
        above_y
    } else {
        // If cat is dragged near top of screen, place popup below the cat instead.
        let below_y = cat_y + SPRITE_SIZE as i32 + GAP;
        let max_y = (work_area.bottom - popup_h - MARGIN).max(work_area.top + MARGIN);
        below_y.clamp(work_area.top + MARGIN, max_y)
    };
    (x, y)
}

/// Full tick-driven controller for the taskbar-walking desktop cat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatActor {
    pub x: i32,
    pub y: i32,
    pub facing: Facing,
    pub state: CatState,
    frame_tick: u32,
    phase_ticks_left: u32,
    fall_velocity: i32,
    scruff_sway: bool,
}

impl CatActor {
    pub fn on_rail(rail: TaskbarRail, start_x: i32) -> Self {
        Self {
            x: rail.clamp_x(start_x),
            y: rail.cat_y(),
            facing: Facing::Right,
            state: CatState::Walking,
            frame_tick: 0,
            phase_ticks_left: 90,
            fall_velocity: 0,
            scruff_sway: false,
        }
    }

    /// Advances the cat by one animation tick (~60ms).
    pub fn tick(&mut self, rail: TaskbarRail, tiredness: TirednessLevel, hover_paused: bool) {
        self.frame_tick = self.frame_tick.wrapping_add(1);

        match self.state {
            CatState::HeldByScruff => return,
            CatState::Falling => {
                self.fall_velocity = (self.fall_velocity + 4).min(28);
                let target_y = rail.cat_y();
                if self.y + self.fall_velocity >= target_y {
                    self.y = target_y;
                    self.x = rail.clamp_x(self.x);
                    self.fall_velocity = 0;
                    self.state = if tiredness == TirednessLevel::Sleeping {
                        CatState::Sleeping
                    } else {
                        CatState::Idle
                    };
                    self.phase_ticks_left = 40;
                } else {
                    self.y += self.fall_velocity;
                }
                return;
            }
            CatState::Petted => {
                if self.phase_ticks_left > 1 {
                    self.phase_ticks_left -= 1;
                } else {
                    self.state = if tiredness == TirednessLevel::Sleeping {
                        CatState::Sleeping
                    } else {
                        CatState::Idle
                    };
                    self.phase_ticks_left = 35;
                }
                return;
            }
            CatState::Sleeping => {
                self.y = rail.cat_y();
                self.x = rail.clamp_x(self.x);
                if tiredness != TirednessLevel::Sleeping {
                    self.state = CatState::Idle;
                    self.phase_ticks_left = 30;
                }
                return;
            }
            CatState::Idle | CatState::Walking | CatState::Sitting => {
                if tiredness == TirednessLevel::Sleeping {
                    self.state = CatState::Sleeping;
                    self.y = rail.cat_y();
                    return;
                }
            }
        }

        // The cat sits down while the user hovers over it or its popup, so clicking is effortless.
        if hover_paused {
            self.state = CatState::Sitting;
            self.y = rail.cat_y();
            self.x = rail.clamp_x(self.x);
            return;
        }
        if self.state == CatState::Sitting {
            // Stand up and look around for a moment before walking again.
            self.state = CatState::Idle;
            self.phase_ticks_left = 20;
        }

        match self.state {
            CatState::Idle => {
                self.y = rail.cat_y();
                self.x = rail.clamp_x(self.x);
                if self.phase_ticks_left > 1 {
                    self.phase_ticks_left -= 1;
                } else {
                    // Exhausted cats stay mostly resting and only shuffle occasionally.
                    self.state = CatState::Walking;
                    self.phase_ticks_left = match tiredness {
                        TirednessLevel::Normal => 110,
                        TirednessLevel::Tired => 75,
                        TirednessLevel::Exhausted => 40,
                        TirednessLevel::Sleeping => 0,
                    };
                }
            }
            CatState::Walking => {
                self.step_walk(rail, tiredness);
                if self.phase_ticks_left > 1 {
                    self.phase_ticks_left -= 1;
                } else {
                    self.state = CatState::Idle;
                    self.phase_ticks_left = match tiredness {
                        TirednessLevel::Normal => 55,
                        TirednessLevel::Tired => 90,
                        TirednessLevel::Exhausted => 140,
                        TirednessLevel::Sleeping => 0,
                    };
                }
            }
            _ => {}
        }
    }

    /// Advances one walking step along the taskbar rail, slowing down as tiredness grows.
    pub fn step_walk(&mut self, rail: TaskbarRail, tiredness: TirednessLevel) {
        if self.state != CatState::Walking {
            return;
        }
        let step = match tiredness {
            TirednessLevel::Normal => 2,
            TirednessLevel::Tired => 1,
            TirednessLevel::Exhausted => {
                if self.frame_tick.is_multiple_of(2) {
                    1
                } else {
                    0
                }
            }
            TirednessLevel::Sleeping => {
                self.state = CatState::Sleeping;
                return;
            }
        };

        let delta = match self.facing {
            Facing::Right => step,
            Facing::Left => -step,
        };
        let next = self.x + delta;
        let clamped = rail.clamp_x(next);
        if clamped != next {
            self.facing = match self.facing {
                Facing::Right => Facing::Left,
                Facing::Left => Facing::Right,
            };
        }
        self.x = clamped;
        self.y = rail.cat_y();
    }

    pub fn pet(&mut self) {
        self.state = CatState::Petted;
        self.phase_ticks_left = 36; // ~2.2s of hearts and happy closed eyes
    }

    pub fn grab_by_scruff(&mut self) {
        self.state = CatState::HeldByScruff;
        self.fall_velocity = 0;
    }

    pub fn drag_to(&mut self, x: i32, y: i32) {
        let dx = x - self.x;
        if dx.abs() >= 2 {
            self.facing = if dx > 0 { Facing::Right } else { Facing::Left };
            self.scruff_sway = !self.scruff_sway;
        }
        self.x = x;
        self.y = y;
    }

    pub fn release_from_scruff(&mut self, rail: TaskbarRail) {
        self.x = rail.clamp_x(self.x);
        if self.y < rail.cat_y() {
            self.state = CatState::Falling;
            self.fall_velocity = 4;
        } else {
            self.y = rail.cat_y();
            self.state = CatState::Idle;
            self.phase_ticks_left = 35;
        }
    }

    /// Selects the exact Figma 64x64 sprite frame for the current state and tiredness.
    pub fn current_sprite(&self, tiredness: TirednessLevel) -> SpriteId {
        match self.state {
            CatState::Walking => {
                let speed_div = match tiredness {
                    TirednessLevel::Normal => 3,
                    TirednessLevel::Tired => 4,
                    TirednessLevel::Exhausted => 6,
                    TirednessLevel::Sleeping => 4,
                };
                match (self.frame_tick / speed_div) % 4 {
                    0 => SpriteId::Walk1,
                    1 => SpriteId::Walk2,
                    2 => SpriteId::Walk3,
                    _ => SpriteId::Walk4,
                }
            }
            CatState::Idle => match tiredness {
                TirednessLevel::Normal => SpriteId::IdleNormal,
                TirednessLevel::Tired => SpriteId::IdleTired,
                TirednessLevel::Exhausted => SpriteId::IdleExhausted,
                TirednessLevel::Sleeping => SpriteId::Sleep1,
            },
            CatState::Sitting => match tiredness {
                TirednessLevel::Normal => SpriteId::SitNormal,
                TirednessLevel::Tired => SpriteId::SitTired,
                TirednessLevel::Exhausted => SpriteId::SitExhausted,
                TirednessLevel::Sleeping => SpriteId::Sleep1,
            },
            CatState::Sleeping => {
                if (self.frame_tick / 12).is_multiple_of(2) {
                    SpriteId::Sleep1
                } else {
                    SpriteId::Sleep2
                }
            }
            CatState::Petted => {
                if (self.frame_tick / 5).is_multiple_of(2) {
                    SpriteId::Pet1
                } else {
                    SpriteId::Pet2
                }
            }
            CatState::HeldByScruff | CatState::Falling => {
                if self.scruff_sway || (self.frame_tick / 6).is_multiple_of(2) {
                    SpriteId::Held1
                } else {
                    SpriteId::Held2
                }
            }
        }
    }

    pub const fn flip_horizontal(&self) -> bool {
        matches!(self.facing, Facing::Left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_rail_puts_the_cat_on_the_dock_or_on_the_floor_beside_it() {
        let area = RectI {
            left: 0,
            top: 38,
            right: 1512,
            bottom: 982,
        };
        let dock = RectI {
            left: 300,
            top: 900,
            right: 1212,
            bottom: 982,
        };
        let on_dock = TaskbarRail {
            left: 300,
            right: 1212,
            taskbar_top: 900,
        };
        assert_eq!(dock_rail(700, Some(dock), area), on_dock);
        // Half on the Dock still counts as on it.
        assert_eq!(dock_rail(300 - 32, Some(dock), area), on_dock);
        assert_eq!(
            dock_rail(300 - 33, Some(dock), area),
            TaskbarRail {
                left: 0,
                right: 300,
                taskbar_top: 982,
            }
        );
        assert_eq!(
            dock_rail(1300, Some(dock), area),
            TaskbarRail {
                left: 1212,
                right: 1512,
                taskbar_top: 982,
            }
        );
        // A gap narrower than the cat is no floor.
        let wide = RectI { left: 40, ..dock };
        assert_eq!(dock_rail(0, Some(wide), area).taskbar_top, 900);
        // Hidden Dock, or one on the side of the screen.
        assert_eq!(
            dock_rail(700, None, area),
            TaskbarRail {
                left: 0,
                right: 1512,
                taskbar_top: 982,
            }
        );
    }

    #[test]
    fn cat_walks_and_bounces_at_taskbar_edges() {
        let rail = TaskbarRail {
            left: 0,
            right: 200,
            taskbar_top: 1032,
        };
        let mut cat = CatActor::on_rail(rail, 135);
        assert_eq!(cat.y, 968);

        cat.step_walk(rail, TirednessLevel::Normal);
        assert_eq!(cat.x, 136);
        assert_eq!(cat.facing, Facing::Left);

        cat.step_walk(rail, TirednessLevel::Normal);
        assert_eq!(cat.x, 134);
    }

    #[test]
    fn sleeping_threshold_puts_cat_to_sleep_and_alternates_breathing_frames() {
        let rail = TaskbarRail {
            left: 0,
            right: 500,
            taskbar_top: 1032,
        };
        let mut cat = CatActor::on_rail(rail, 100);
        cat.tick(rail, TirednessLevel::Sleeping, false);
        assert_eq!(cat.state, CatState::Sleeping);
        assert_eq!(
            cat.current_sprite(TirednessLevel::Sleeping),
            SpriteId::Sleep1
        );
        for _ in 0..12 {
            cat.tick(rail, TirednessLevel::Sleeping, false);
        }
        assert_eq!(
            cat.current_sprite(TirednessLevel::Sleeping),
            SpriteId::Sleep2
        );
    }

    #[test]
    fn scruff_drag_and_release_falls_back_onto_rail() {
        let rail = TaskbarRail {
            left: 0,
            right: 1920,
            taskbar_top: 1032,
        };
        let mut cat = CatActor::on_rail(rail, 300);
        cat.grab_by_scruff();
        cat.drag_to(900, 600);
        assert_eq!(cat.state, CatState::HeldByScruff);

        cat.release_from_scruff(rail);
        assert_eq!(cat.state, CatState::Falling);
        for _ in 0..40 {
            cat.tick(rail, TirednessLevel::Normal, false);
        }
        assert_eq!(cat.x, 900);
        assert_eq!(cat.y, 968);
        assert_eq!(cat.state, CatState::Idle);
    }

    const RAIL: TaskbarRail = TaskbarRail {
        left: 0,
        right: 1920,
        taskbar_top: 1032,
    };

    #[test]
    fn hovering_makes_the_cat_sit_still_and_leaving_lets_it_walk_again() {
        let mut cat = CatActor::on_rail(RAIL, 500);
        cat.tick(RAIL, TirednessLevel::Normal, false);
        assert_eq!(cat.state, CatState::Walking);

        cat.tick(RAIL, TirednessLevel::Normal, true);
        assert_eq!(cat.state, CatState::Sitting);
        assert_eq!(
            cat.current_sprite(TirednessLevel::Normal),
            SpriteId::SitNormal
        );
        let (x, y) = (cat.x, cat.y);
        for _ in 0..200 {
            cat.tick(RAIL, TirednessLevel::Normal, true);
        }
        assert_eq!((cat.state, cat.x, cat.y), (CatState::Sitting, x, y));

        cat.tick(RAIL, TirednessLevel::Normal, false);
        assert_eq!(cat.state, CatState::Idle);
        assert_eq!(
            cat.current_sprite(TirednessLevel::Normal),
            SpriteId::IdleNormal
        );
        for _ in 0..20 {
            cat.tick(RAIL, TirednessLevel::Normal, false);
        }
        assert_eq!(cat.state, CatState::Walking);
    }

    #[test]
    fn sitting_cat_shows_the_face_of_its_tiredness() {
        let mut cat = CatActor::on_rail(RAIL, 500);
        cat.tick(RAIL, TirednessLevel::Tired, true);
        assert_eq!(
            cat.current_sprite(TirednessLevel::Normal),
            SpriteId::SitNormal
        );
        assert_eq!(
            cat.current_sprite(TirednessLevel::Tired),
            SpriteId::SitTired
        );
        assert_eq!(
            cat.current_sprite(TirednessLevel::Exhausted),
            SpriteId::SitExhausted
        );
    }

    #[test]
    fn hovering_does_not_wake_a_sleeping_cat_and_a_limit_reset_wakes_it_sitting() {
        let mut cat = CatActor::on_rail(RAIL, 500);
        cat.tick(RAIL, TirednessLevel::Sleeping, false);
        cat.tick(RAIL, TirednessLevel::Sleeping, true);
        assert_eq!(cat.state, CatState::Sleeping);

        cat.tick(RAIL, TirednessLevel::Normal, true);
        assert_eq!(cat.state, CatState::Idle);
        cat.tick(RAIL, TirednessLevel::Normal, true);
        assert_eq!(cat.state, CatState::Sitting);

        // A limit running out puts even a seated cat to sleep.
        cat.tick(RAIL, TirednessLevel::Sleeping, true);
        assert_eq!(cat.state, CatState::Sleeping);
    }

    #[test]
    fn petting_a_seated_cat_plays_the_pet_animation_then_it_sits_again() {
        let mut cat = CatActor::on_rail(RAIL, 500);
        cat.tick(RAIL, TirednessLevel::Normal, true);
        cat.pet();
        cat.tick(RAIL, TirednessLevel::Normal, true);
        assert_eq!(cat.state, CatState::Petted);
        for _ in 0..40 {
            cat.tick(RAIL, TirednessLevel::Normal, true);
        }
        assert_eq!(cat.state, CatState::Sitting);
    }

    #[test]
    fn popup_origin_centers_above_cat_with_10px_gap_and_clamps_edges() {
        let work = RectI {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        // Matches Figma context frame: cat center 462 -> popup left 302, gap 10px above y=528
        let (x, y) = compute_popup_origin(430, 528, 320, 423, work);
        assert_eq!((x, y), (302, 95));

        // Near left screen edge -> clamped to margin 8
        let (lx, _) = compute_popup_origin(10, 968, 320, 423, work);
        assert_eq!(lx, 8);

        // Near right screen edge -> clamped to right - width - margin
        let (rx, _) = compute_popup_origin(1850, 968, 320, 423, work);
        assert_eq!(rx, 1920 - 320 - 8);
    }
}
