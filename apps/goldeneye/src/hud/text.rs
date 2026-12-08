//! Host text placement inside a native pixel rectangle.
use ge_assets::frontend_font::Glyph;
use ge_core::hud::text_box::PixelRect;
use ge_render::frontend::Quad;

const SPACE: u16 = 0x20;
const BACKSLASH: u16 = 0x5c;
const LETTER_N: u16 = 0x6e;

/// One glyph on the reference canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
}

impl Placement {
    pub fn quad(self, texture: u32, color: [f32; 4]) -> Quad {
        Quad {
            texture,
            rect: self.rect,
            uv: self.uv,
            color,
        }
    }
}

/// Split at literal backslash-`n` pairs, then into space-separated words.
fn lines(units: &[u16]) -> Vec<&[u16]> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < units.len() {
        if units[index] == BACKSLASH && units.get(index + 1) == Some(&LETTER_N) {
            out.push(&units[start..index]);
            index += 2;
            start = index;
        } else {
            index += 1;
        }
    }
    out.push(&units[start..]);
    out
}

/// Place glyphs left-aligned from the rectangle origin. Glyph advance and
/// height are the font's native layout words times `scale`; a word that would
/// cross the right edge starts a new line. Glyphs absent from the font are
/// skipped. Placement does not clip to the rectangle height.
pub fn place_text<'a>(
    units: &[u16],
    rect: PixelRect,
    scale: f32,
    glyph: impl Fn(u16) -> Option<&'a Glyph>,
) -> Vec<Placement> {
    let mut out = Vec::new();
    let left = rect.x as f32;
    let right = left + rect.width as f32;
    let mut y = rect.y as f32;
    for line in lines(units) {
        let mut x = left;
        let mut line_height = 0_f32;
        for word in line.split_inclusive(|unit| *unit == SPACE) {
            let width: f32 = word
                .iter()
                .filter_map(|unit| glyph(*unit))
                .map(|g| f32::from(g.width) * scale)
                .sum();
            if x > left && x + width > right {
                y += line_height;
                x = left;
                line_height = 0.;
            }
            for unit in word {
                let Some(g) = glyph(*unit) else { continue };
                let w = f32::from(g.width) * scale;
                let h = f32::from(g.height) * scale;
                if *unit != SPACE {
                    out.push(Placement {
                        rect: [x, y, w, h],
                        uv: [g.uv_min[0], g.uv_min[1], g.uv_max[0], g.uv_max[1]],
                    });
                }
                x += w;
                line_height = line_height.max(h);
            }
        }
        if line_height == 0. {
            line_height = glyph(SPACE).map_or(0., |g| f32::from(g.height) * scale);
        }
        y += line_height;
    }
    out
}
