//! Pictures, fonts and words of the match display, read from the disc when the
//! game starts. Anything missing is reported and replaced, so a match can
//! always start.
use super::{HudFont, TextSource, font_images, read_font};
use ge_assets::{edb::Edb, resource::GameAssets, tpl::RgbaImage};
use ge_render::frontend::{Layer, Quad};
use std::collections::BTreeMap;

/// Holds the original's display pictures.
const ART_RESOURCE: &str = "0x01090029";
/// The window's ids for them. The numbers inside the file repeat the menu
/// file's, so they cannot be used directly.
const ART_IDS: u32 = 0x2000;

/// A picture, by its place in the file's texture list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Art {
    /// The left arm, a triangle pointing right.
    ReticleArm = 0x37,
    ReticleDot = 0x38,
    /// The top left quarter of the overlay for low health.
    LowHealth = 0x43,
    HitMarker = 0x63,
    /// A dot.
    Blip = 0x87,
    /// An arrowhead pointing up.
    ArrowBlip = 0x88,
    /// An arc above the centre.
    DamageMark = 0xba,
}

impl Art {
    const ALL: [Self; 7] = [
        Self::ReticleArm,
        Self::ReticleDot,
        Self::LowHealth,
        Self::HitMarker,
        Self::Blip,
        Self::ArrowBlip,
        Self::DamageMark,
    ];

    pub const fn texture(self) -> u32 {
        ART_IDS + self as u32
    }

    /// One texel in place of a missing picture. A solid shape still marks a
    /// spot, but a solid overlay would hide the view.
    fn stand_in(self) -> RgbaImage {
        RgbaImage {
            width: 1,
            height: 1,
            pixels: vec![if self == Self::LowHealth { 0 } else { 255 }; 4],
        }
    }
}

/// The original's fonts for each kind of text in half of a split screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Text,
    Prompt,
    Result,
}

impl Face {
    const fn font(self) -> u32 {
        match self {
            Self::Text => 0x0700_0030,
            Self::Prompt => 0x0700_002e,
            Self::Result => 0x0700_002f,
        }
    }
}

/// The match's words in the disc's own text, or plain English without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    pub reload: String,
    pub low_ammo: String,
    pub no_ammo: String,
    pub name: String,
    pub kills: String,
    pub deaths: String,
    pub score: String,
    /// Holds `%s` for the killer's name.
    pub killed_by: String,
    pub killed_yourself: String,
    pub won: String,
    pub lost: String,
    pub drawn: String,
}

impl Default for Words {
    fn default() -> Self {
        Self::from_disc(|_| None)
    }
}

impl Words {
    fn from_disc(mut text: impl FnMut(u32) -> Option<String>) -> Self {
        let mut word = |token, plain: &str| {
            text(token)
                .filter(|text| !text.trim().is_empty())
                .unwrap_or_else(|| plain.to_owned())
        };
        Self {
            reload: word(0x4300_0e3c, "Reload"),
            low_ammo: word(0x4300_0e38, "Low ammo"),
            no_ammo: word(0x4300_0e39, "No ammo"),
            name: word(0x4300_0ede, "Name"),
            kills: word(0x4300_0edd, "Kills"),
            deaths: word(0x4300_0edb, "Deaths"),
            score: word(0x4300_0ee0, "Score"),
            killed_by: word(0x4300_0f45, "Killed by %s"),
            killed_yourself: word(0x4300_0fd2, "You killed yourself"),
            won: word(0x4300_1289, "Game won"),
            lost: word(0x4300_1287, "Game lost"),
            drawn: word(0x4300_1288, "Game drawn"),
        }
    }
}

#[derive(Default)]
pub struct MatchKit {
    fonts: BTreeMap<u32, HudFont>,
    pub words: Words,
}

impl MatchKit {
    /// Adds the display's pictures and fonts to the window's `images`.
    pub fn load(
        assets: &mut GameAssets,
        fonts: &Edb,
        images: &mut BTreeMap<u32, RgbaImage>,
    ) -> Self {
        let art = assets.load_edb(ART_RESOURCE);
        for art_id in Art::ALL {
            let decoded = match &art {
                Ok(edb) => edb.decode_texture(0x8600_0000 + art_id as u32, 0, 0),
                Err(error) => Err(anyhow::anyhow!("{error:#}")),
            };
            let image = decoded.unwrap_or_else(|error| {
                eprintln!("match picture {art_id:?} unavailable: {error:#}");
                art_id.stand_in()
            });
            images.insert(art_id.texture(), image);
        }
        // Their absence must not stop the menus.
        let loaded = font_images(fonts).and_then(|atlases| {
            images.extend(atlases);
            super::FONTS
                .iter()
                .map(|&id| Ok((id, read_font(fonts, id)?)))
                .collect()
        });
        let fonts = loaded.unwrap_or_else(|error| {
            eprintln!("mission HUD fonts unavailable: {error:#}");
            BTreeMap::new()
        });
        let words = match assets.load_edb("o_text.edb") {
            Ok(text) => Words::from_disc(|token| {
                let units = text
                    .units(token)
                    .inspect_err(|error| eprintln!("match text {token:08x}: {error:#}"))
                    .ok()??;
                String::from_utf16(&units).ok()
            }),
            Err(error) => {
                eprintln!("match text unavailable: {error:#}");
                Words::default()
            }
        };
        Self { fonts, words }
    }

    /// Draws one line and nothing without the font. `align` places `x` on the
    /// line: 0 at its left end, 1 at its right. A line wider than `most` is
    /// drawn smaller.
    #[expect(clippy::too_many_arguments, reason = "One line's full placement.")]
    pub fn text(
        &self,
        out: &mut Vec<Layer>,
        face: Face,
        line: &str,
        align: f32,
        [x, top]: [f32; 2],
        height: f32,
        most: f32,
        color: [f32; 4],
    ) {
        let Some(font) = self.fonts.get(&face.font()) else {
            return;
        };
        let glyphs = || {
            line.encode_utf16()
                .filter_map(|unit| font.font.body.glyph(unit))
        };
        let wide = |glyph: &ge_assets::frontend_font::Glyph| {
            f32::from(glyph.width) * height / f32::from(glyph.height.max(1))
        };
        let natural = glyphs().map(wide).sum::<f32>();
        let shrink = if natural > most { most / natural } else { 1. };
        // The smaller line stays in the middle of its height.
        let top = top + height * (1. - shrink) * 0.5;
        let mut x = x - align * natural * shrink;
        for glyph in glyphs() {
            let width = wide(glyph) * shrink;
            out.push(
                Quad {
                    texture: font.texture,
                    rect: [x, top, width, height * shrink],
                    uv: [
                        glyph.uv_min[0],
                        glyph.uv_min[1],
                        glyph.uv_max[0],
                        glyph.uv_max[1],
                    ],
                    color,
                }
                .into(),
            );
            x += width;
        }
    }
}

#[cfg(test)]
#[path = "tests/match_kit.rs"]
mod tests;
