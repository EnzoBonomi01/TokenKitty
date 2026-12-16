//! Writes every cat sprite (7 breeds x 16 frames) as a 64x64 PNG, rendered by
//! `tokenkitty-core` exactly as the app draws it, for the promo video.
//!
//! Usage: cargo run --release -- <out-dir> [<out-dir> ...]

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

use tokenkitty_core::breed::CatBreed;
use tokenkitty_core::sprite::{SPRITE_SIZE, SpriteFrame, SpriteId};

fn name(id: SpriteId) -> &'static str {
    match id {
        SpriteId::Walk1 => "walk1",
        SpriteId::Walk2 => "walk2",
        SpriteId::Walk3 => "walk3",
        SpriteId::Walk4 => "walk4",
        SpriteId::IdleNormal => "idle_normal",
        SpriteId::IdleTired => "idle_tired",
        SpriteId::IdleExhausted => "idle_exhausted",
        SpriteId::Sleep1 => "sleep1",
        SpriteId::Sleep2 => "sleep2",
        SpriteId::Pet1 => "pet1",
        SpriteId::Pet2 => "pet2",
        SpriteId::Held1 => "held1",
        SpriteId::Held2 => "held2",
        SpriteId::SitNormal => "sit_normal",
        SpriteId::SitTired => "sit_tired",
        SpriteId::SitExhausted => "sit_exhausted",
    }
}

fn main() {
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        !dirs.is_empty(),
        "usage: tokenkitty-sprite-export <out-dir>..."
    );
    for dir in &dirs {
        fs::create_dir_all(dir).expect("create output dir");
        for breed in CatBreed::ALL {
            for id in SpriteId::ALL {
                let frame = SpriteFrame::render(breed, id, false);
                let bytes: Vec<u8> = frame
                    .pixels()
                    .iter()
                    .flat_map(|p| [p.r, p.g, p.b, p.a])
                    .collect();
                let path = Path::new(dir).join(format!("{}_{}.png", breed.id(), name(id)));
                let file = BufWriter::new(File::create(&path).expect("create png"));
                let mut enc = png::Encoder::new(file, SPRITE_SIZE as u32, SPRITE_SIZE as u32);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header()
                    .and_then(|mut w| w.write_image_data(&bytes))
                    .expect("write png");
            }
        }
    }
}
