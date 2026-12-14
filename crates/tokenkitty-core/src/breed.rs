use serde::{Deserialize, Serialize};

/// A 4-byte straight RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    /// Converts straight RGBA to premultiplied BGRA (the pixel layout required by Win32 `UpdateLayeredWindow`).
    pub fn to_premultiplied_bgra(self) -> [u8; 4] {
        let a = u16::from(self.a);
        let r = ((u16::from(self.r) * a + 127) / 255) as u8;
        let g = ((u16::from(self.g) * a + 127) / 255) as u8;
        let b = ((u16::from(self.b) * a + 127) / 255) as u8;
        [b, g, r, self.a]
    }
}

/// The 7 cat breeds selected in product design (page `02 · Gato` in Figma).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatBreed {
    #[default]
    GrayTabby,
    OrangeTabby,
    Black,
    White,
    Tuxedo,
    Siamese,
    Calico,
}

impl CatBreed {
    pub const ALL: [Self; 7] = [
        Self::OrangeTabby,
        Self::GrayTabby,
        Self::Black,
        Self::White,
        Self::Tuxedo,
        Self::Siamese,
        Self::Calico,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::OrangeTabby => "orange_tabby",
            Self::GrayTabby => "gray_tabby",
            Self::Black => "black",
            Self::White => "white",
            Self::Tuxedo => "tuxedo",
            Self::Siamese => "siamese",
            Self::Calico => "calico",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "orange_tabby" | "orange" | "laranja" => Some(Self::OrangeTabby),
            "gray_tabby" | "gray" | "grey" | "cinza" => Some(Self::GrayTabby),
            "black" | "preto" => Some(Self::Black),
            "white" | "branco" => Some(Self::White),
            "tuxedo" | "frajola" => Some(Self::Tuxedo),
            "siamese" | "siames" => Some(Self::Siamese),
            "calico" | "tricolor" => Some(Self::Calico),
            _ => None,
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::OrangeTabby => "Laranja rajado",
            Self::GrayTabby => "Cinza rajado",
            Self::Black => "Preto",
            Self::White => "Branco",
            Self::Tuxedo => "Frajola",
            Self::Siamese => "Siamês",
            Self::Calico => "Tricolor",
        }
    }

    /// Maps a base palette slot `1..=19` (from `sprites_data::BASE_PALETTE`) to the exact
    /// Figma color for this breed. Slots `14..=19` are state accents (sweat, Zzz, blush, heart)
    /// and remain identical across all breeds.
    pub const fn map_base_slot(self, slot: u8) -> Rgba {
        use crate::sprites_data::BASE_PALETTE;

        if slot == 0 || (slot as usize) > BASE_PALETTE.len() {
            return Rgba::TRANSPARENT;
        }
        if slot >= 14 {
            return BASE_PALETTE[(slot - 1) as usize];
        }

        // Slots 1..=13 in BASE_PALETTE (GrayTabby):
        // 1:#22242e outline, 2:#bcc2cf highlight, 3:#9198a8 primary, 4:#7a8092 shade,
        // 5:#626779 deep shadow, 6:#5d6274 leg shadow, 7:#4b4f60 stripes,
        // 8:#eeebe4 muzzle/chest light, 9:#d3cfc6 muzzle/chest shade,
        // 10:#e08b95 inner ear/nose, 11:#c06d78 ear/nose dark, 12:#1b1d24 eye, 13:#ffffff eye shine
        match self {
            Self::GrayTabby => BASE_PALETTE[(slot - 1) as usize],
            Self::OrangeTabby => match slot {
                1 => Rgba::rgb(0x3a, 0x21, 0x16),
                2 => Rgba::rgb(0xfb, 0xc2, 0x7c),
                3 => Rgba::rgb(0xee, 0x8f, 0x3e),
                4 => Rgba::rgb(0xd7, 0x76, 0x33),
                5 => Rgba::rgb(0xc0, 0x60, 0x2b),
                6 => Rgba::rgb(0xd7, 0x76, 0x33),
                7 => Rgba::rgb(0xc8, 0x65, 0x2b),
                8 => Rgba::rgb(0xfd, 0xe9, 0xcc),
                9 => Rgba::rgb(0xec, 0xd2, 0xb0),
                10 => Rgba::rgb(0xec, 0x7f, 0x8a),
                11 => Rgba::rgb(0xc9, 0x63, 0x6f),
                12 => Rgba::rgb(0x2a, 0x1a, 0x14),
                13 => Rgba::rgb(0xff, 0xff, 0xff),
                _ => Rgba::TRANSPARENT,
            },
            Self::Black => match slot {
                1 => Rgba::rgb(0x0b, 0x0b, 0x10),
                2 => Rgba::rgb(0x55, 0x55, 0x6f),
                3 | 6 | 7 | 8 => Rgba::rgb(0x30, 0x30, 0x3e),
                4 | 9 => Rgba::rgb(0x26, 0x26, 0x33),
                5 => Rgba::rgb(0x1c, 0x1c, 0x26),
                10 => Rgba::rgb(0xb0, 0x6e, 0x78),
                11 => Rgba::rgb(0x8e, 0x55, 0x60),
                12 => Rgba::rgb(0xe9, 0xcb, 0x4a),
                13 => Rgba::rgb(0xff, 0xfb, 0xe0),
                _ => Rgba::TRANSPARENT,
            },
            Self::White => match slot {
                1 => Rgba::rgb(0x4a, 0x48, 0x59),
                2 => Rgba::rgb(0xff, 0xff, 0xff),
                3 | 6 | 7 | 8 => Rgba::rgb(0xf6, 0xf3, 0xec),
                4 | 9 => Rgba::rgb(0xe3, 0xdf, 0xe8),
                5 => Rgba::rgb(0xd2, 0xcd, 0xdd),
                10 => Rgba::rgb(0xf3, 0x9a, 0xa6),
                11 => Rgba::rgb(0xd9, 0x7c, 0x8a),
                12 => Rgba::rgb(0x4a, 0x86, 0xd8),
                13 => Rgba::rgb(0xff, 0xff, 0xff),
                _ => Rgba::TRANSPARENT,
            },
            Self::Tuxedo => match slot {
                1 => Rgba::rgb(0x0b, 0x0b, 0x10),
                2 => Rgba::rgb(0x55, 0x55, 0x6f),
                3 | 6 | 7 => Rgba::rgb(0x30, 0x30, 0x3e),
                4 => Rgba::rgb(0x26, 0x26, 0x33),
                5 => Rgba::rgb(0x1c, 0x1c, 0x26),
                8 => Rgba::rgb(0xf4, 0xf1, 0xe9),
                9 => Rgba::rgb(0xe2, 0xde, 0xd8),
                10 => Rgba::rgb(0xec, 0x98, 0xa2),
                11 => Rgba::rgb(0xc9, 0x7a, 0x86),
                12 => Rgba::rgb(0xe9, 0xcb, 0x4a),
                13 => Rgba::rgb(0xff, 0xfb, 0xe0),
                _ => Rgba::TRANSPARENT,
            },
            Self::Siamese => match slot {
                1 => Rgba::rgb(0x3b, 0x2a, 0x22),
                2 => Rgba::rgb(0xfb, 0xf4, 0xe8),
                3 | 6 | 7 => Rgba::rgb(0xef, 0xe3, 0xcf),
                4 => Rgba::rgb(0xe0, 0xd0, 0xb8),
                5 => Rgba::rgb(0xcd, 0xbb, 0xa0),
                8 => Rgba::rgb(0x5a, 0x40, 0x34),
                9 => Rgba::rgb(0x4b, 0x34, 0x2a),
                10 => Rgba::rgb(0x9a, 0x6a, 0x66),
                11 => Rgba::rgb(0x7d, 0x54, 0x50),
                12 => Rgba::rgb(0x5a, 0x9b, 0xe0),
                13 => Rgba::rgb(0xff, 0xff, 0xff),
                _ => Rgba::TRANSPARENT,
            },
            Self::Calico => match slot {
                1 => Rgba::rgb(0x3a, 0x2a, 0x24),
                2 => Rgba::rgb(0xff, 0xff, 0xff),
                3 | 6 | 7 | 8 => Rgba::rgb(0xf6, 0xf3, 0xec),
                4 | 9 => Rgba::rgb(0xe6, 0xe1, 0xdc),
                5 => Rgba::rgb(0xd4, 0xcf, 0xd9),
                10 => Rgba::rgb(0xf3, 0x9a, 0xa6),
                11 => Rgba::rgb(0xd9, 0x7c, 0x8a),
                12 => Rgba::rgb(0x6f, 0x9e, 0x3e),
                13 => Rgba::rgb(0xff, 0xff, 0xff),
                _ => Rgba::TRANSPARENT,
            },
        }
    }

    /// Maps a base slot with spatial coat patterning for `Tuxedo`, `Siamese`, and `Calico`
    /// on animated frames (`Walk`, `Tired`, `Sleep`, `Pet`, `Held`).
    pub fn map_animated_pixel(
        self,
        slot: u8,
        x: usize,
        y: usize,
        min_x: usize,
        max_y: usize,
    ) -> Rgba {
        let base = self.map_base_slot(slot);
        let is_coat = matches!(slot, 2..=7);
        if !is_coat {
            return base;
        }
        match self {
            Self::Tuxedo => {
                // White socks on the lowest 4 pixels of standing/walking/dangling paws.
                if y + 4 >= max_y && y >= 52 {
                    match slot {
                        4 => Rgba::rgb(0xe2, 0xde, 0xd8),
                        5 => Rgba::rgb(0xcf, 0xca, 0xd6),
                        _ => Rgba::rgb(0xf4, 0xf1, 0xe9),
                    }
                } else {
                    base
                }
            }
            Self::Siamese => {
                // Chocolate points on ear tips, tail, and lowest paw tips.
                let is_ear = y <= 24;
                let is_paw = y + 5 >= max_y && y >= 50;
                let is_tail = x <= min_x + 7;
                if is_ear || is_paw || is_tail {
                    match slot {
                        2 => Rgba::rgb(0x7a, 0x5a, 0x4a),
                        4 => Rgba::rgb(0x4b, 0x34, 0x2a),
                        5 => Rgba::rgb(0x3f, 0x2b, 0x22),
                        _ => Rgba::rgb(0x5a, 0x40, 0x34),
                    }
                } else {
                    base
                }
            }
            Self::Calico => {
                // Orange patch over left ear/back/tail, charcoal patch over right ear/hip.
                let orange_patch =
                    (x <= min_x + 12 && y <= 46) || ((34..=44).contains(&x) && y <= 31);
                let dark_patch = (x >= 45 && y <= 34)
                    || ((min_x + 13..=min_x + 24).contains(&x) && (38..=50).contains(&y));
                if orange_patch {
                    match slot {
                        2 => Rgba::rgb(0xfb, 0xc2, 0x7c),
                        4 => Rgba::rgb(0xd7, 0x76, 0x33),
                        _ => Rgba::rgb(0xee, 0x8f, 0x3e),
                    }
                } else if dark_patch {
                    match slot {
                        2 => Rgba::rgb(0x55, 0x55, 0x6f),
                        4 => Rgba::rgb(0x2a, 0x2a, 0x35),
                        5 => Rgba::rgb(0x1e, 0x1e, 0x28),
                        _ => Rgba::rgb(0x34, 0x34, 0x3f),
                    }
                } else {
                    base
                }
            }
            _ => base,
        }
    }
}

/// The cat's coat: one of the 7 ready-made Figma breeds, or any color the user picks.
/// A custom coat recolors only the fur (palette slots `1..=7`, derived from the base color);
/// muzzle, ears, eyes and state accents keep the gray tabby values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatCoat {
    Breed(CatBreed),
    Custom(Rgba),
}

impl From<CatBreed> for CatCoat {
    fn from(breed: CatBreed) -> Self {
        Self::Breed(breed)
    }
}

impl CatCoat {
    /// Label shown under the cat's name in the popup.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Breed(breed) => breed.display_name(),
            Self::Custom(_) => "Cor personalizada",
        }
    }

    pub fn map_animated_pixel(
        self,
        slot: u8,
        x: usize,
        y: usize,
        min_x: usize,
        max_y: usize,
    ) -> Rgba {
        match self {
            Self::Breed(breed) => breed.map_animated_pixel(slot, x, y, min_x, max_y),
            Self::Custom(base) => match slot {
                1..=7 => custom_fur_palette(base)[usize::from(slot - 1)],
                _ => CatBreed::GrayTabby.map_base_slot(slot),
            },
        }
    }
}

/// Derives the 7 fur slots (outline, highlight, primary, shade, deep shadow, leg shadow, stripes)
/// from one base color, keeping the lightness steps of the gray tabby palette.
pub fn custom_fur_palette(base: Rgba) -> [Rgba; 7] {
    let (h, s, l) = rgb_to_hsl(base);
    let shade = |dl: f32| hsl_to_rgb(h, s, (l + dl).clamp(0.04, 0.97));
    [
        hsl_to_rgb(h, s * 0.35, 0.14),
        shade(0.16),
        Rgba::rgb(base.r, base.g, base.b),
        shade(-0.07),
        shade(-0.13),
        shade(-0.14),
        shade(-0.20),
    ]
}

/// Parses `#rrggbb` or `rrggbb` (case-insensitive, surrounding spaces ignored).
pub fn parse_hex_color(input: &str) -> Option<Rgba> {
    let hex = input.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Rgba::rgb(channel(0)?, channel(2)?, channel(4)?))
}

/// Formats a color as `#RRGGBB`.
pub fn format_hex_color(color: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

fn rgb_to_hsl(c: Rgba) -> (f32, f32, f32) {
    let r = f32::from(c.r) / 255.0;
    let g = f32::from(c.g) / 255.0;
    let b = f32::from(c.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f32::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Rgba {
    let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    if s <= f32::EPSILON {
        let v = to_u8(l);
        return Rgba::rgb(v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Rgba::rgb(
        to_u8(hue(h + 1.0 / 3.0)),
        to_u8(hue(h)),
        to_u8(hue(h - 1.0 / 3.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lightness(c: Rgba) -> f32 {
        rgb_to_hsl(c).2
    }

    #[test]
    fn hex_colors_parse_and_format_roundtrip() {
        let lilac = parse_hex_color("#9b8ce0").unwrap();
        assert_eq!(lilac, Rgba::rgb(0x9b, 0x8c, 0xe0));
        assert_eq!(format_hex_color(lilac), "#9B8CE0");
        assert_eq!(parse_hex_color("  9B8CE0 "), Some(lilac));
        assert_eq!(parse_hex_color("#9b8ce"), None);
        assert_eq!(parse_hex_color("#zzzzzz"), None);
        assert_eq!(parse_hex_color(""), None);
    }

    #[test]
    fn custom_fur_keeps_base_and_orders_shades_by_lightness() {
        let base = Rgba::rgb(0x9b, 0x8c, 0xe0);
        let [outline, highlight, primary, shade, deep, leg, stripes] = custom_fur_palette(base);
        assert_eq!(primary, base);
        assert!(lightness(highlight) > lightness(primary));
        assert!(lightness(primary) > lightness(shade));
        assert!(lightness(shade) > lightness(deep));
        assert!(lightness(deep) > lightness(stripes));
        assert!(lightness(leg) <= lightness(deep));
        assert!(lightness(outline) < 0.2);
    }

    #[test]
    fn custom_coat_recolors_fur_only() {
        let coat = CatCoat::Custom(Rgba::rgb(0x9b, 0x8c, 0xe0));
        // Fur primary follows the chosen color.
        assert_eq!(
            coat.map_animated_pixel(3, 40, 30, 4, 62),
            Rgba::rgb(0x9b, 0x8c, 0xe0)
        );
        // Eyes, nose and muzzle stay identical to the gray tabby.
        for slot in [8, 10, 12, 13, 18] {
            assert_eq!(
                coat.map_animated_pixel(slot, 40, 30, 4, 62),
                CatBreed::GrayTabby.map_base_slot(slot)
            );
        }
        assert_eq!(coat.label(), "Cor personalizada");
        assert_eq!(CatCoat::from(CatBreed::Siamese).label(), "Siamês");
    }

    #[test]
    fn all_seven_breeds_roundtrip_ids_and_have_distinct_names() {
        assert_eq!(CatBreed::ALL.len(), 7);
        for (i, a) in CatBreed::ALL.iter().enumerate() {
            assert_eq!(CatBreed::from_id(a.id()), Some(*a));
            assert!(!a.display_name().is_empty());
            for b in &CatBreed::ALL[i + 1..] {
                assert_ne!(a.display_name(), b.display_name());
                assert_ne!(a.id(), b.id());
            }
        }
    }

    #[test]
    fn state_effect_accents_stay_unchanged_across_all_breeds() {
        for breed in CatBreed::ALL {
            assert_eq!(breed.map_base_slot(18), Rgba::rgb(0xff, 0x5f, 0x7a)); // heart
            assert_eq!(breed.map_base_slot(16), Rgba::rgb(0xc9, 0xd3, 0xff)); // sleep Zzz
            assert_eq!(breed.map_base_slot(14), Rgba::rgb(0x8e, 0xc5, 0xff)); // sweat
        }
    }

    #[test]
    fn premultiplied_bgra_scales_rgb_by_alpha() {
        let half_red = Rgba::new(255, 0, 0, 128);
        assert_eq!(half_red.to_premultiplied_bgra(), [0, 0, 128, 128]);
        assert_eq!(Rgba::TRANSPARENT.to_premultiplied_bgra(), [0, 0, 0, 0]);
    }
}
