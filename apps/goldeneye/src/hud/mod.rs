//! Host adapter from `ge_core::hud` requests to frontend draw layers.
//!
//! Tokens resolve through the same `o_text` lookup the menus use, and glyphs
//! come from the `o_bondfont` fonts named by each request. The native text
//! object's alignment halfwords, wrapping and glyph spacing are not decoded,
//! so placement here is a host presentation: lines start at the rectangle's
//! left edge, literal backslash-`n` pairs break lines, and words wrap at the
//! rectangle width. Panel sprite elements are reported, not drawn, because
//! their textures are not yet located.
//!
//! Not wired into live gameplay.
#![expect(
    dead_code,
    reason = "The HUD adapter is staged until the mission loop owns a hint panel and notice list."
)]
mod text;

use anyhow::{Context, Result};
use ge_assets::{
    edb::Edb, frontend_font::FrontendFont, frontend_text::Budget, resource::GameAssets,
    tpl::RgbaImage,
};
use ge_core::hud::{
    hints::PanelFrame,
    notices::{NOTICE_FONT, Notice},
    text_box::{PixelRect, TextRequest, Viewport, text_box_rect},
};
use ge_render::frontend::Layer;
use std::collections::BTreeMap;

pub use text::place_text;

/// The native HUD viewport is drawn onto the 640x480 reference canvas.
pub const CANVAS: Viewport = Viewport {
    width: 640,
    height: 480,
};

/// Fonts named by the hint panel and notice requests.
const FONTS: [u32; 3] = [0x0700_002e, 0x0700_002f, 0x0700_0030];
const TEXT_BUDGET: Budget = Budget {
    pages: 256,
    rows_per_page: 16_384,
    code_units: 4_096,
};

pub struct HudFont {
    pub font: FrontendFont,
    pub texture: u32,
}

pub struct HudAssets {
    text: Edb,
    pub fonts: BTreeMap<u32, HudFont>,
    pub images: BTreeMap<u32, RgbaImage>,
}

/// Draw output plus requests the adapter could not present.
#[derive(Default)]
pub struct HudLayers {
    pub layers: Vec<Layer>,
    /// Tokens whose text lookup returned nothing.
    pub missing_text: Vec<u32>,
    /// Requests naming a font that is not loaded.
    pub missing_font: Vec<u32>,
    /// Panel element updates that need sprite textures not yet located.
    pub undrawn_elements: usize,
}

impl HudAssets {
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        let text = assets.load_edb("o_text.edb")?;
        let font_edb = assets.load_edb("o_bondfont.edb")?;
        let mut fonts = BTreeMap::new();
        let mut images = BTreeMap::new();
        for id in FONTS {
            let font = font_edb
                .frontend_font(id)?
                .with_context(|| format!("HUD font {id:#010x} is absent"))?;
            let texture = font_edb
                .textures
                .get(font.body.texture_selector_raw as usize)
                .context("HUD font texture selector outside directory")?
                .hash;
            if let std::collections::btree_map::Entry::Vacant(slot) = images.entry(texture) {
                slot.insert(font_edb.decode_texture(texture, 0, 0)?);
            }
            fonts.insert(id, HudFont { font, texture });
        }
        Ok(Self {
            text,
            fonts,
            images,
        })
    }

    /// Resolve a raw text token through the shared lookup.
    pub fn text(&self, token: u32) -> Result<Option<Vec<u16>>> {
        Ok(self
            .text
            .frontend_text(token, TEXT_BUDGET)?
            .map(|text| text.text.encode_utf16().collect()))
    }

    fn draw(
        &self,
        out: &mut HudLayers,
        font: u32,
        units: &[u16],
        rect: PixelRect,
        scale: f32,
        alpha: u8,
    ) {
        let Some(font) = self.fonts.get(&font) else {
            out.missing_font.push(font);
            return;
        };
        let color = [1., 1., 1., f32::from(alpha) / 255.];
        let glyph = |unit| font.font.body.glyph(unit);
        for placed in place_text(units, rect, scale, glyph) {
            out.layers.push(placed.quad(font.texture, color).into());
        }
    }

    /// Present one hint panel frame. `squeeze` is the native presentation
    /// byte consulted by the text-box setter.
    pub fn panel_layers(&self, frame: &PanelFrame, squeeze: bool) -> Result<HudLayers> {
        let mut out = HudLayers {
            undrawn_elements: frame.elements.len(),
            ..HudLayers::default()
        };
        for request in &frame.texts {
            self.request(&mut out, request, squeeze)?;
        }
        Ok(out)
    }

    fn request(&self, out: &mut HudLayers, request: &TextRequest, squeeze: bool) -> Result<()> {
        let Some(units) = self.text(request.token)? else {
            out.missing_text.push(request.token);
            return Ok(());
        };
        let rect = text_box_rect(request.rect, CANVAS, squeeze);
        self.draw(
            out,
            request.font,
            &units,
            rect,
            request.scale,
            request.color[3],
        );
        Ok(())
    }

    /// Present the retained notice items after `NoticeQueue::frame`.
    pub fn notice_layers(&self, items: &[Notice]) -> HudLayers {
        let mut out = HudLayers::default();
        for item in items {
            if item.text_missing {
                out.missing_text.push(item.token);
            }
            let Some(rect) = item.rect else { continue };
            let scale = item.scale.unwrap_or(1.);
            self.draw(
                &mut out,
                NOTICE_FONT,
                item.visible_text(),
                rect,
                scale,
                item.alpha,
            );
        }
        out
    }

    /// Host measurement for `NoticeQueue::frame`: the placed text height.
    pub fn measure(&self, item: &Notice) -> Option<i32> {
        let font = self.fonts.get(&NOTICE_FONT)?;
        let rect = item.rect?;
        let placed = place_text(
            item.visible_text(),
            rect,
            item.scale.unwrap_or(1.),
            |unit| font.font.body.glyph(unit),
        );
        let bottom = placed
            .iter()
            .map(|p| p.rect[1] + p.rect[3])
            .fold(f32::NAN, f32::max);
        bottom
            .is_finite()
            .then(|| (bottom - rect.y as f32).ceil() as i32)
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
