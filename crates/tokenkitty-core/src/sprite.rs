use crate::breed::{CatBreed, CatCoat, Rgba};
use crate::sprites_data;

/// Fixed 1x sprite dimension decided in product design (64x64 pixels).
pub const SPRITE_SIZE: usize = 64;

/// Top-left corner of the cat's head inside the 64x64 idle sprite (Figma `cat/rosto/*`).
pub const FACE_ORIGIN: (usize, usize) = (33, 13);

/// Side of the square head crop shown in the popup avatar (Figma `cat/rosto/*`, 28x28).
pub const FACE_SIZE: usize = 28;

/// Default alpha threshold used by per-pixel `WM_NCHITTEST` hit-testing.
pub const HIT_TEST_ALPHA_THRESHOLD: u8 = 10;

/// Exact scruff (cangote) grab anchor from Figma `Pendurado 1/2` (`cursor` tip relative to `sprite` at 1x).
pub const SCRUFF_ANCHOR_RIGHT: (i32, i32) = (29, 27);

/// Returns the `(x, y)` scruff grab anchor in 64x64 sprite coordinates, mirrored when facing left.
pub const fn scruff_anchor(flip_horizontal: bool) -> (i32, i32) {
    if flip_horizontal {
        (
            SPRITE_SIZE as i32 - 1 - SCRUFF_ANCHOR_RIGHT.0,
            SCRUFF_ANCHOR_RIGHT.1,
        )
    } else {
        SCRUFF_ANCHOR_RIGHT
    }
}

/// All 16 animation frames exported from Figma page `02 · Gato`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteId {
    Walk1,
    Walk2,
    Walk3,
    Walk4,
    IdleNormal,
    IdleTired,
    IdleExhausted,
    Sleep1,
    Sleep2,
    Pet1,
    Pet2,
    Held1,
    Held2,
    SitNormal,
    SitTired,
    SitExhausted,
}

impl SpriteId {
    pub const ALL: [Self; 16] = [
        Self::Walk1,
        Self::Walk2,
        Self::Walk3,
        Self::Walk4,
        Self::IdleNormal,
        Self::IdleTired,
        Self::IdleExhausted,
        Self::Sleep1,
        Self::Sleep2,
        Self::Pet1,
        Self::Pet2,
        Self::Held1,
        Self::Held2,
        Self::SitNormal,
        Self::SitTired,
        Self::SitExhausted,
    ];

    /// The standing frame a sitting frame was drawn from, or the frame itself.
    /// While the cat sits, hit-testing also covers this pose so the pointer that made it sit
    /// does not fall on a pixel the sitting cat no longer covers.
    pub const fn standing_pose(self) -> Self {
        match self {
            Self::SitNormal => Self::IdleNormal,
            Self::SitTired => Self::IdleTired,
            Self::SitExhausted => Self::IdleExhausted,
            other => other,
        }
    }

    fn spans(self) -> &'static [(u8, u8, u8, u8)] {
        match self {
            Self::Walk1 => sprites_data::WALK_1,
            Self::Walk2 => sprites_data::WALK_2,
            Self::Walk3 => sprites_data::WALK_3,
            Self::Walk4 => sprites_data::WALK_4,
            Self::IdleNormal => sprites_data::IDLE_NORMAL,
            Self::IdleTired => sprites_data::IDLE_TIRED,
            Self::IdleExhausted => sprites_data::IDLE_EXHAUSTED,
            Self::Sleep1 => sprites_data::SLEEP_1,
            Self::Sleep2 => sprites_data::SLEEP_2,
            Self::Pet1 => sprites_data::PET_1,
            Self::Pet2 => sprites_data::PET_2,
            Self::Held1 => sprites_data::HELD_1,
            Self::Held2 => sprites_data::HELD_2,
            Self::SitNormal => sprites_data::SIT_NORMAL,
            Self::SitTired => sprites_data::SIT_TIRED,
            Self::SitExhausted => sprites_data::SIT_EXHAUSTED,
        }
    }
}

/// An RGBA 64x64 sprite frame ready to be converted to premultiplied BGRA for `UpdateLayeredWindow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrame {
    pixels: Vec<Rgba>,
}

impl SpriteFrame {
    pub fn empty() -> Self {
        Self {
            pixels: vec![Rgba::TRANSPARENT; SPRITE_SIZE * SPRITE_SIZE],
        }
    }

    pub fn from_pixels(pixels: Vec<Rgba>) -> Option<Self> {
        if pixels.len() == SPRITE_SIZE * SPRITE_SIZE {
            Some(Self { pixels })
        } else {
            None
        }
    }

    /// Renders a pixel-exact 64x64 Figma sprite for the given coat, animation frame, and direction.
    pub fn render(coat: impl Into<CatCoat>, sprite_id: SpriteId, flip_horizontal: bool) -> Self {
        let coat = coat.into();
        let mut frame = Self::empty();

        // For patterned breeds in IdleNormal, render the exact Figma breed card pixel-for-pixel.
        if sprite_id == SpriteId::IdleNormal
            && let CatCoat::Breed(breed) = coat
        {
            let exact = match breed {
                CatBreed::Tuxedo => Some((
                    sprites_data::TUXEDO_IDLE_SPANS,
                    sprites_data::TUXEDO_IDLE_PALETTE,
                )),
                CatBreed::Siamese => Some((
                    sprites_data::SIAMESE_IDLE_SPANS,
                    sprites_data::SIAMESE_IDLE_PALETTE,
                )),
                CatBreed::Calico => Some((
                    sprites_data::CALICO_IDLE_SPANS,
                    sprites_data::CALICO_IDLE_PALETTE,
                )),
                _ => None,
            };
            if let Some((spans, palette)) = exact {
                for &(y, x, len, color_idx) in spans {
                    let color = palette[(color_idx - 1) as usize];
                    for dx in 0..len {
                        let px = usize::from(x + dx);
                        let py = usize::from(y);
                        let dst_x = if flip_horizontal {
                            SPRITE_SIZE - 1 - px
                        } else {
                            px
                        };
                        frame.set_pixel(dst_x, py, color);
                    }
                }
                return frame;
            }
        }

        let spans = sprite_id.spans();
        let mut min_x = SPRITE_SIZE;
        let mut max_y = 0usize;
        for &(y, x, _len, _slot) in spans {
            min_x = min_x.min(usize::from(x));
            max_y = max_y.max(usize::from(y));
        }

        for &(y, x, len, slot) in spans {
            let py = usize::from(y);
            for dx in 0..len {
                let px = usize::from(x + dx);
                let color = coat.map_animated_pixel(slot, px, py, min_x, max_y);
                let dst_x = if flip_horizontal {
                    SPRITE_SIZE - 1 - px
                } else {
                    px
                };
                frame.set_pixel(dst_x, py, color);
            }
        }

        frame
    }

    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, color: Rgba) {
        if x < SPRITE_SIZE && y < SPRITE_SIZE {
            self.pixels[y * SPRITE_SIZE + x] = color;
        }
    }

    pub fn get_pixel(&self, x: usize, y: usize) -> Option<Rgba> {
        if x < SPRITE_SIZE && y < SPRITE_SIZE {
            Some(self.pixels[y * SPRITE_SIZE + x])
        } else {
            None
        }
    }

    /// Fills the transparent pixels of this frame with `below`. Used to widen the hit area.
    pub fn over(&self, below: &Self) -> Self {
        let pixels = self
            .pixels
            .iter()
            .zip(&below.pixels)
            .map(|(&top, &bottom)| if top.a > 0 { top } else { bottom })
            .collect();
        Self { pixels }
    }

    /// Returns `true` when `(x, y)` hits a visible pixel on the cat sprite.
    pub fn hit_test(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 {
            return false;
        }
        self.get_pixel(x as usize, y as usize)
            .is_some_and(|px| px.a >= HIT_TEST_ALPHA_THRESHOLD)
    }

    /// Encodes the frame as top-down premultiplied BGRA bytes (`64 * 64 * 4 = 16_384` bytes).
    pub fn to_premultiplied_bgra(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(SPRITE_SIZE * SPRITE_SIZE * 4);
        for &px in &self.pixels {
            buf.extend_from_slice(&px.to_premultiplied_bgra());
        }
        buf
    }

    /// Returns the 28x28 head crop (row-major RGBA) of the idle sprite, as drawn in the popup avatar.
    pub fn face_pixels(coat: impl Into<CatCoat>) -> Vec<Rgba> {
        let idle = Self::render(coat, SpriteId::IdleNormal, false);
        let (ox, oy) = FACE_ORIGIN;
        let mut out = Vec::with_capacity(FACE_SIZE * FACE_SIZE);
        for y in 0..FACE_SIZE {
            for x in 0..FACE_SIZE {
                out.push(idle.get_pixel(ox + x, oy + y).unwrap_or(Rgba::TRANSPARENT));
            }
        }
        out
    }

    /// Renders a crisp 32x32 BGRA tray icon cropped around the cat's head so it stays legible at 16px/32px.
    pub fn tray_icon_32_bgra(coat: impl Into<CatCoat>) -> Vec<u8> {
        let idle = Self::render(coat, SpriteId::IdleNormal, false);
        // Cat head sits around x: 32..62, y: 12..42 in the 64x64 sprite.
        let crop_x = 30usize;
        let crop_y = 12usize;
        let mut out = Vec::with_capacity(32 * 32 * 4);
        for y in 0..32 {
            for x in 0..32 {
                let px = idle
                    .get_pixel(crop_x + x, crop_y + y)
                    .unwrap_or(Rgba::TRANSPARENT);
                out.extend_from_slice(&[px.b, px.g, px.r, px.a]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_16_sprites_render_non_empty_for_all_7_breeds() {
        for breed in CatBreed::ALL {
            for sprite_id in SpriteId::ALL {
                let frame = SpriteFrame::render(breed, sprite_id, false);
                let visible = frame.pixels().iter().filter(|p| p.a > 0).count();
                assert!(
                    visible > 200,
                    "expected visible pixels for {:?}/{:?}, got {}",
                    breed,
                    sprite_id,
                    visible
                );
            }
        }
    }

    #[test]
    fn hit_test_is_transparent_in_corners_and_opaque_on_cat_body() {
        let frame = SpriteFrame::render(CatBreed::GrayTabby, SpriteId::IdleNormal, false);
        assert!(!frame.hit_test(0, 0));
        assert!(!frame.hit_test(-1, 30));
        assert!(!frame.hit_test(64, 30));
        assert!(frame.hit_test(42, 30)); // head
        assert!(frame.hit_test(30, 48)); // body
    }

    #[test]
    fn horizontal_flip_mirrors_pixels_cleanly() {
        let right = SpriteFrame::render(CatBreed::OrangeTabby, SpriteId::Walk1, false);
        let left = SpriteFrame::render(CatBreed::OrangeTabby, SpriteId::Walk1, true);
        for y in 0..SPRITE_SIZE {
            for x in 0..SPRITE_SIZE {
                assert_eq!(
                    right.get_pixel(x, y),
                    left.get_pixel(SPRITE_SIZE - 1 - x, y)
                );
            }
        }
    }

    #[test]
    fn premultiplied_buffer_and_tray_icon_have_exact_sizes() {
        let frame = SpriteFrame::render(CatBreed::Tuxedo, SpriteId::IdleNormal, false);
        assert_eq!(
            frame.to_premultiplied_bgra().len(),
            SPRITE_SIZE * SPRITE_SIZE * 4
        );
        assert_eq!(
            SpriteFrame::tray_icon_32_bgra(CatBreed::Calico).len(),
            32 * 32 * 4
        );
    }

    #[test]
    fn face_crop_is_the_head_of_the_idle_sprite() {
        let coat = CatCoat::Breed(CatBreed::GrayTabby);
        let face = SpriteFrame::face_pixels(coat);
        assert_eq!(face.len(), FACE_SIZE * FACE_SIZE);
        let idle = SpriteFrame::render(coat, SpriteId::IdleNormal, false);
        for y in 0..FACE_SIZE {
            for x in 0..FACE_SIZE {
                assert_eq!(
                    Some(face[y * FACE_SIZE + x]),
                    idle.get_pixel(FACE_ORIGIN.0 + x, FACE_ORIGIN.1 + y)
                );
            }
        }
        assert!(face.iter().filter(|p| p.a > 0).count() > 400);
        // Left ear tip sits at sprite (35, 13) -> crop (2, 0).
        assert!(face[2].a > 0);
    }

    #[test]
    fn custom_coat_renders_every_frame_with_chosen_fur() {
        let lilac = Rgba::rgb(0x9b, 0x8c, 0xe0);
        for sprite_id in SpriteId::ALL {
            let frame = SpriteFrame::render(CatCoat::Custom(lilac), sprite_id, false);
            assert!(frame.pixels().iter().filter(|p| p.a > 0).count() > 200);
            assert!(frame.pixels().contains(&lilac), "{sprite_id:?}");
        }
    }

    fn lowest_visible_row(frame: &SpriteFrame) -> usize {
        (0..SPRITE_SIZE)
            .rev()
            .find(|&y| (0..SPRITE_SIZE).any(|x| frame.hit_test(x as i32, y as i32)))
            .expect("frame has visible pixels")
    }

    #[test]
    fn sitting_frames_keep_the_idle_head_and_rest_on_the_taskbar() {
        for sit in [
            SpriteId::SitNormal,
            SpriteId::SitTired,
            SpriteId::SitExhausted,
        ] {
            let stand = sit.standing_pose();
            assert_ne!(stand, sit);
            for breed in CatBreed::ALL {
                let sitting = SpriteFrame::render(breed, sit, false);
                let standing = SpriteFrame::render(breed, stand, false);
                // Three breeds draw IdleNormal from their own Figma card, not the shared head.
                let exact_idle_card = stand == SpriteId::IdleNormal
                    && matches!(
                        breed,
                        CatBreed::Tuxedo | CatBreed::Siamese | CatBreed::Calico
                    );
                // Above the neck the head is the idle head, so it does not jump when the cat sits.
                if !exact_idle_card {
                    for y in 0..=38 {
                        for x in 33..SPRITE_SIZE {
                            assert_eq!(
                                sitting.get_pixel(x, y),
                                standing.get_pixel(x, y),
                                "{breed:?}/{sit:?} head pixel ({x}, {y})"
                            );
                        }
                    }
                }
                // Paws on the same line as the standing cat (the exhausted tail dips 1px lower).
                let paws = SpriteFrame::render(breed, SpriteId::IdleNormal, false);
                assert_eq!(lowest_visible_row(&sitting), lowest_visible_row(&paws));
            }
        }
    }

    #[test]
    fn standing_pose_maps_only_the_sitting_frames() {
        assert_eq!(SpriteId::SitTired.standing_pose(), SpriteId::IdleTired);
        assert_eq!(SpriteId::Walk2.standing_pose(), SpriteId::Walk2);
        assert_eq!(SpriteId::Sleep1.standing_pose(), SpriteId::Sleep1);
    }

    #[test]
    fn over_keeps_the_top_frame_and_adds_the_hit_area_below() {
        let sitting = SpriteFrame::render(CatBreed::GrayTabby, SpriteId::SitNormal, false);
        let standing = SpriteFrame::render(CatBreed::GrayTabby, SpriteId::IdleNormal, false);
        let merged = sitting.over(&standing);
        // The raised tail of the standing cat (x 5..9, y 26..40) is empty while sitting.
        assert!(standing.hit_test(7, 30));
        assert!(!sitting.hit_test(7, 30));
        assert!(merged.hit_test(7, 30));
        for y in 0..SPRITE_SIZE {
            for x in 0..SPRITE_SIZE {
                let (xi, yi) = (x as i32, y as i32);
                assert_eq!(
                    merged.hit_test(xi, yi),
                    sitting.hit_test(xi, yi) || standing.hit_test(xi, yi)
                );
                if sitting.hit_test(xi, yi) {
                    assert_eq!(merged.get_pixel(x, y), sitting.get_pixel(x, y));
                }
            }
        }
    }

    #[test]
    fn scruff_anchor_mirrors_horizontally_on_64x64_grid() {
        assert_eq!(scruff_anchor(false), (29, 27));
        assert_eq!(scruff_anchor(true), (34, 27));
    }
}
