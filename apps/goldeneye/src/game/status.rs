//! Gameplay HUD: the reticle and the ammunition, health and armor readouts.
//!
//! The original HUD's draw rules (constructor `8018b8d0`) are not
//! reconstructed and its art is not located. The look and placement here are
//! authored for the native host and are not evidence of parity.
use crate::{
    frontend::{BLUE, WHITE},
    menu::view::sprite,
};
use ge_render::frontend::Layer;

/// Rounds of the current weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ammo {
    pub magazine: u32,
    /// `None` when the weapon has no counted reserve.
    pub reserve: Option<u32>,
}

/// What the mission reports for the HUD. `None` means no producer, or nothing
/// to show; the HUD never draws a made-up value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerStatus {
    pub ammo: Option<Ammo>,
    /// Fraction of full health, 0 to 1.
    pub health: Option<f32>,
    /// Fraction of full body armor, 0 to 1.
    pub armor: Option<f32>,
}

const SHADOW: [f32; 4] = [0., 0., 0., 0.6];
const RED: [f32; 4] = [0.86, 0.25, 0.18, 1.];
const MARGIN: f32 = 28.;
const BOTTOM: f32 = 40.;
const BAR: [f32; 2] = [120., 7.];

/// Draws a string ending at an x position: right, top, height, color.
pub trait Text: Fn(&mut Vec<Layer>, &str, f32, f32, f32, [f32; 4]) {}
impl<T: Fn(&mut Vec<Layer>, &str, f32, f32, f32, [f32; 4])> Text for T {}

/// One player's reticle and readouts for a view of `size` pixels, to draw
/// with `ge_render::frontend::Fit::Fill`. `aim` is a fraction of the view.
pub fn layers(
    status: &PlayerStatus,
    aim: Option<[f32; 2]>,
    size: [u32; 2],
    text: impl Text,
) -> Vec<Layer> {
    // Work in square units, at least 640 by 480 of them, so that marks keep
    // their shape and the readouts reach the corners of any view.
    let [width, height] = size.map(|n| n.max(1) as f32);
    let scale = (width / 640.).min(height / 480.);
    let extent = [width / scale, height / scale];
    let mut out = Vec::new();
    if let Some(point) = aim {
        reticle(&mut out, [point[0] * extent[0], point[1] * extent[1]]);
    }
    readouts(&mut out, status, extent, text);
    for layer in &mut out {
        if let Layer::Quad(quad) = layer {
            for (index, value) in quad.rect.iter_mut().enumerate() {
                *value *= [640., 480.][index % 2] / extent[index % 2];
            }
        }
    }
    out
}

/// Four ticks and a dot around the aim point.
fn reticle(out: &mut Vec<Layer>, [x, y]: [f32; 2]) {
    // Offsets from the aim point: left, right, up, down, dot.
    let marks = [
        [-12., -0.75, 7., 1.5],
        [5., -0.75, 7., 1.5],
        [-0.75, -12., 1.5, 7.],
        [-0.75, 5., 1.5, 7.],
        [-1., -1., 2., 2.],
    ];
    for (grow, color) in [(0.75, SHADOW), (0., [1., 1., 1., 0.9])] {
        for [dx, dy, w, h] in marks {
            sprite(
                out,
                0,
                [x + dx - grow, y + dy - grow, w + 2. * grow, h + 2. * grow],
                color,
            );
        }
    }
}

/// Health and armor bars at the lower left, ammunition at the lower right.
fn readouts(out: &mut Vec<Layer>, status: &PlayerStatus, extent: [f32; 2], text: impl Text) {
    let baseline = extent[1] - BOTTOM;
    let bars = [(status.health, RED), (status.armor, BLUE)];
    let mut y = baseline - BAR[1];
    for (fraction, color) in bars {
        let Some(fraction) = fraction.filter(|value| value.is_finite()) else {
            continue;
        };
        sprite(
            out,
            0,
            [MARGIN - 1., y - 1., BAR[0] + 2., BAR[1] + 2.],
            SHADOW,
        );
        let filled = BAR[0] * fraction.clamp(0., 1.);
        if filled > 0. {
            sprite(out, 0, [MARGIN, y, filled, BAR[1]], color);
        }
        y -= BAR[1] + 5.;
    }
    if let Some(ammo) = status.ammo {
        let line = match ammo.reserve {
            Some(reserve) => format!("{} / {reserve}", ammo.magazine),
            None => ammo.magazine.to_string(),
        };
        let (right, top, height) = (extent[0] - MARGIN, baseline - 24., 24.);
        text(out, &line, right + 1.5, top + 1.5, height, SHADOW);
        text(out, &line, right, top, height, WHITE);
    }
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
