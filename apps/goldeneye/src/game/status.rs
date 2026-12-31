//! Gameplay HUD. A match draws the original's display from `versus`; outside a
//! match, the health, armor and ammunition readouts are authored for the native
//! host and are not evidence of parity.
mod draw;
mod versus;

use crate::{
    frontend::{BLUE, WHITE},
    game::{live_triggers::Offer, pickups::Note},
    hud::{Face, Words},
    menu::view::sprite,
};
use ge_core::{combat::Ammo, hud::player::Display, versus::VersusStatus};
use ge_render::frontend::Layer;

/// What the mission reports for the HUD. `None` means no producer, or nothing
/// to show; the HUD never draws a made-up value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerStatus {
    pub ammo: Option<Ammo>,
    /// Fraction of full health, 0 to 1.
    pub health: Option<f32>,
    /// Fraction of full body armor, 0 to 1.
    pub armor: Option<f32>,
    /// The reticle, marks, messages and radar.
    pub display: Display,
    /// What the player's button for Continue is called; `None` without one.
    pub confirm: Option<&'static str>,
    /// Present in a versus match.
    pub versus: Option<VersusStatus>,
    pub pickup: Option<Note>,
}

const SHADOW: [f32; 4] = [0., 0., 0., 0.6];
const RED: [f32; 4] = [0.86, 0.25, 0.18, 1.];
const MARGIN: f32 = 28.;
const BOTTOM: f32 = 40.;
const BAR: [f32; 2] = [120., 7.];

/// Draws a line: font, words, align, anchor, height, greatest width, color. The align fraction
/// places the anchor on the line: 0 at its left end, 1 at its right.
pub trait Text: Fn(&mut Vec<Layer>, Face, &str, f32, [f32; 2], f32, f32, [f32; 4]) {}
impl<T: Fn(&mut Vec<Layer>, Face, &str, f32, [f32; 2], f32, f32, [f32; 4])> Text for T {}

fn shadowed(
    out: &mut Vec<Layer>,
    text: &impl Text,
    line: &str,
    align: f32,
    [x, top]: [f32; 2],
    height: f32,
    color: [f32; 4],
) {
    text(
        out,
        Face::Result,
        line,
        align,
        [x + 1.5, top + 1.5],
        height,
        f32::INFINITY,
        SHADOW,
    );
    text(
        out,
        Face::Result,
        line,
        align,
        [x, top],
        height,
        f32::INFINITY,
        color,
    );
}

/// What a view needs besides the player's status.
pub struct Scene<'a> {
    /// The view in pixels.
    pub size: [u32; 2],
    /// The view is half of a split screen.
    pub split: bool,
    /// The view fills a phone, whose touch controls cover its lower corners
    /// and both ends of its top edge.
    pub phone: bool,
    /// Where the player aims, as fractions of the view.
    pub aim: Option<[f32; 2]>,
    /// Where shots landed, as fractions of the view.
    pub impacts: &'a [[f32; 2]],
    /// World heading the player looks along, in radians; zero faces +Z.
    pub heading: f32,
    /// Players' names by slot.
    pub names: &'a [String],
    pub words: &'a Words,
}

impl Scene<'_> {
    /// Width of the view in its heights.
    fn width(&self) -> f32 {
        let [width, height] = self.size.map(|n| n.max(1) as f32);
        width / height
    }
}

/// One player's reticle and readouts, to draw with
/// `ge_render::frontend::Fit::Fill`.
pub fn layers(status: &PlayerStatus, scene: &Scene, text: impl Text) -> Vec<Layer> {
    let mut out = solo(status, scene, &text);
    let mut view = Vec::new();
    let over = status.versus.is_some_and(|versus| versus.result.is_some());
    if let (false, Some([x, y])) = (over, scene.aim) {
        versus::reticle(&mut view, status, [x * scene.width(), y]);
    }
    versus::layers(&mut view, status, scene, &text);
    draw::to_canvas(&mut view, [scene.width(), 1.]);
    out.extend(view);
    out
}

/// Shot marks, and outside a match the health, armor and ammunition.
fn solo(status: &PlayerStatus, scene: &Scene, text: &impl Text) -> Vec<Layer> {
    // Work in square units, at least 640 by 480 of them, so that marks keep
    // their shape and the readouts reach the corners of any view.
    let [width, height] = scene.size.map(|n| n.max(1) as f32);
    let scale = (width / 640.).min(height / 480.);
    let extent = [width / scale, height / scale];
    let mut out = Vec::new();
    for [x, y] in scene.impacts {
        let [x, y] = [x * extent[0], y * extent[1]];
        sprite(&mut out, 0, [x - 2.5, y - 2.5, 5., 5.], SHADOW);
        sprite(
            &mut out,
            0,
            [x - 1.5, y - 1.5, 3., 3.],
            [1., 0.75, 0.3, 0.9],
        );
    }
    if status.versus.is_none() {
        readouts(&mut out, status, extent, scene.phone, text);
    }
    if let Some(note) = status.pickup {
        let line = match note {
            Note::Swap(button) => format!("{button}  Swap weapon"),
            Note::Offer(button, Offer::Use) => format!("{button}  Use"),
            Note::Offer(button, Offer::Open) => format!("{button}  Open door"),
            Note::Ammunition => "Ammo picked up".to_owned(),
            Note::Swapped => "Weapon swapped".to_owned(),
        };
        let position = [extent[0] * 0.5, extent[1] * 0.5 + 50.];
        shadowed(&mut out, text, &line, 0.5, position, 20., WHITE);
    }
    draw::to_canvas(&mut out, extent);
    out
}

/// Health and armor bars at the lower left, ammunition at the lower right. A
/// phone shows them side by side at the top centre.
fn readouts(
    out: &mut Vec<Layer>,
    status: &PlayerStatus,
    extent: [f32; 2],
    phone: bool,
    text: &impl Text,
) {
    let ([left, mut y], ammo_at, align) = if phone {
        let centre = extent[0] * 0.5;
        // Upright, the page's buttons take the whole top edge.
        let top = if extent[1] > extent[0] { 120. } else { 20. };
        ([centre - 10. - BAR[0], top + 17.], [centre + 10., top], 0.)
    } else {
        let baseline = extent[1] - BOTTOM;
        let ammo = [extent[0] - MARGIN, baseline - 24.];
        ([MARGIN, baseline - BAR[1]], ammo, 1.)
    };
    let bars = [(status.health, RED), (status.armor, BLUE)];
    for (fraction, color) in bars {
        let Some(fraction) = fraction.filter(|value| value.is_finite()) else {
            continue;
        };
        sprite(
            out,
            0,
            [left - 1., y - 1., BAR[0] + 2., BAR[1] + 2.],
            SHADOW,
        );
        let filled = BAR[0] * fraction.clamp(0., 1.);
        if filled > 0. {
            sprite(out, 0, [left, y, filled, BAR[1]], color);
        }
        y -= BAR[1] + 5.;
    }
    if let Some(ammo) = status.ammo {
        let line = format!("{} / {}", ammo.magazine, ammo.reserve);
        shadowed(out, text, &line, align, ammo_at, 24., WHITE);
    }
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
