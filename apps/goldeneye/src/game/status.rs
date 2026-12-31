//! Gameplay HUD: the reticle, the ammunition, health and armor readouts, and
//! the versus match line.
//!
//! The original HUD's draw rules (constructor `8018b8d0`) are not
//! reconstructed and its art is not located. The look and placement here are
//! authored for the native host and are not evidence of parity.
use crate::{
    frontend::{BLUE, WHITE},
    menu::view::sprite,
};
use ge_core::{
    combat::Ammo,
    versus::{MatchResult, VersusStatus},
};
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
    /// Present in a versus match.
    pub versus: Option<VersusStatus>,
}

/// Where a view shows its readouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Health at the lower left, ammunition at the lower right and the match
    /// at the upper right.
    Corners,
    /// In one column at the top centre. A phone's touch controls cover its
    /// corners, and in portrait the row above this column.
    TopCentre,
}

const SHADOW: [f32; 4] = [0., 0., 0., 0.6];
const RED: [f32; 4] = [0.86, 0.25, 0.18, 1.];
const MARGIN: f32 = 28.;
const BOTTOM: f32 = 40.;
const BAR: [f32; 2] = [120., 7.];

/// Draws a string: anchor x, top, height, color. The align fraction places the
/// anchor on the string: 0 at its left end, 1 at its right.
pub trait Text: Fn(&mut Vec<Layer>, &str, f32, f32, f32, f32, [f32; 4]) {}
impl<T: Fn(&mut Vec<Layer>, &str, f32, f32, f32, f32, [f32; 4])> Text for T {}

fn shadowed(
    out: &mut Vec<Layer>,
    text: &impl Text,
    line: &str,
    align: f32,
    [x, top]: [f32; 2],
    height: f32,
    color: [f32; 4],
) {
    text(out, line, align, x + 1.5, top + 1.5, height, SHADOW);
    text(out, line, align, x, top, height, color);
}

/// One player's reticle and readouts for a view of `size` pixels, to draw
/// with `ge_render::frontend::Fit::Fill`. `aim` and
/// `impacts`, where shots landed, are fractions of the view.
pub fn layers(
    status: &PlayerStatus,
    aim: Option<[f32; 2]>,
    impacts: &[[f32; 2]],
    size: [u32; 2],
    place: Place,
    text: impl Text,
) -> Vec<Layer> {
    // Work in square units, at least 640 by 480 of them, so that marks keep
    // their shape and the readouts reach the corners of any view.
    let [width, height] = size.map(|n| n.max(1) as f32);
    let scale = (width / 640.).min(height / 480.);
    let extent = [width / scale, height / scale];
    let mut out = Vec::new();
    let units = |point: [f32; 2]| [point[0] * extent[0], point[1] * extent[1]];
    for [x, y] in impacts.iter().copied().map(units) {
        sprite(&mut out, 0, [x - 2.5, y - 2.5, 5., 5.], SHADOW);
        sprite(
            &mut out,
            0,
            [x - 1.5, y - 1.5, 3., 3.],
            [1., 0.75, 0.3, 0.9],
        );
    }
    if let Some(point) = aim {
        reticle(&mut out, units(point));
    }
    // The match line's top, and what the readouts are placed by.
    let (match_line, ammo, bars) = match place {
        Place::Corners => {
            let baseline = extent[1] - BOTTOM;
            (
                ([extent[0] - MARGIN, 20.], 1.),
                ([extent[0] - MARGIN, baseline - 24.], 1.),
                [MARGIN, baseline - BAR[1]],
            )
        }
        Place::TopCentre => {
            let centre = extent[0] * 0.5;
            let top = if height > width { 120. } else { 20. };
            let row = top + if status.versus.is_some() { 46. } else { 0. };
            (
                ([centre, top], 0.5),
                ([centre + 10., row], 0.),
                [centre - 10. - BAR[0], row + 17.],
            )
        }
    };
    readouts(&mut out, status, ammo, bars, &text);
    if let Some(versus) = &status.versus {
        match_lines(&mut out, versus, extent, match_line, &text);
    }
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

/// Ammunition at a position with an align fraction, and the health and armor
/// bars with the lower bar's upper left corner at `[left, y]`.
fn readouts(
    out: &mut Vec<Layer>,
    status: &PlayerStatus,
    (position, align): ([f32; 2], f32),
    [left, mut y]: [f32; 2],
    text: &impl Text,
) {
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
        shadowed(out, text, &line, align, position, 24., WHITE);
    }
}

/// Scores and clock at a position with an align fraction, and the respawn
/// countdown or the result across the middle.
fn match_lines(
    out: &mut Vec<Layer>,
    versus: &VersusStatus,
    extent: [f32; 2],
    ([x, top], align): ([f32; 2], f32),
    text: &impl Text,
) {
    let score = format!(
        "You {}   Rival {}   First to {}",
        versus.score, versus.opponent_score, versus.target_score
    );
    shadowed(out, text, &score, align, [x, top], 18., WHITE);
    // Whole seconds, rounded up so that zero means time is out.
    let whole = |seconds: f32| seconds.max(0.).ceil() as u32;
    if let Some(remaining) = versus.remaining_seconds {
        let remaining = whole(remaining);
        let clock = format!("{}:{:02}", remaining / 60, remaining % 60);
        shadowed(out, text, &clock, align, [x, top + 22.], 18., WHITE);
    }
    let banner = match (versus.result, versus.respawn_seconds) {
        (Some(MatchResult::Won), _) => "You win".to_owned(),
        (Some(MatchResult::Lost), _) => "You lose".to_owned(),
        (Some(MatchResult::Draw), _) => "Draw".to_owned(),
        (None, Some(seconds)) => format!("Back in {}", whole(seconds)),
        (None, None) => return,
    };
    let position = [extent[0] * 0.5, extent[1] * 0.5 - 60.];
    shadowed(out, text, &banner, 0.5, position, 36., WHITE);
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
