//! Pointer-position turning (player virtual `+0x1b8`, `8012a930` ->
//! `80109120`) and the mode 1/2 pitch auto-level (`80167c30`).
//!
//! On the pointer path the command intake `80108350` turns the filtered
//! cursor into the look pair the turn update reads: the view turns at a rate
//! set by how far the cursor sits from the screen centre, not by cursor
//! motion. Host `sin`/`cos`/`powf` stand in for the source routines.
use super::TurnSettings;
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_PI_2;

/// Seconds of held look-y input before auto-level resumes (`806e9650`).
pub const AUTO_LEVEL_DELAY: f32 = f32::from_bits(0x3f4c_cccd);
/// Look-y magnitude at or below which auto-level treats the input as idle.
const LOOK_IDLE: f32 = f32::from_bits(0x3a83_126f);
/// Move magnitude above which the delay counts down.
const MOVING: f32 = f32::from_bits(0x3d4c_cccd);

/// Player `+0x748`/`+0x74c`: the turn rate ramps in while `remaining` runs
/// down. The reset writes four seconds to both.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TurnRamp {
    pub remaining: f32,
    pub duration: f32,
}

/// The response curve selected by settings byte 9 (`80008a60`).
pub fn response_curve(t: f32, kind: u8) -> f32 {
    match kind {
        1 => 1.0 - (t * FRAC_PI_2).cos(),
        2 => 1.0 - ((t * t) * FRAC_PI_2).cos(),
        3 => ((t * t) * FRAC_PI_2).sin(),
        4 => (t + (1.0 - (t * FRAC_PI_2).cos())) * 0.5,
        _ => t,
    }
}

#[allow(
    clippy::manual_clamp,
    reason = "Source comparisons test the upper bound first"
)]
fn bounded(value: f32, lower: f32, upper: f32) -> f32 {
    if value >= upper {
        upper
    } else if value <= lower {
        lower
    } else {
        value
    }
}

fn axis(value: f32, dead: f32, outer: f32, minimum: f32, curve: u8) -> f32 {
    let value = if value < dead && -dead < value {
        0.0
    } else {
        value
    };
    let value = bounded(value, -1.0, 1.0);
    let magnitude = value.abs();
    if magnitude < dead {
        return magnitude;
    }
    let t = bounded((magnitude - dead) * (1.0 / (outer - dead)), 0.0, 1.0);
    let rate = bounded(response_curve(t, curve) + minimum, minimum, 1.0);
    if value < 0.0 { -rate } else { rate }
}

/// One call for a screen cursor in `0..=1` (y down). The result is the look
/// pair, x right and y up. `enabled` is the pointer-enabled byte or the
/// command's cursor-active byte; when both are clear the source writes zero
/// and leaves the ramp alone.
pub fn pointer_turn(
    cursor: [f32; 2],
    settings: TurnSettings,
    enabled: bool,
    ramp: &mut TurnRamp,
    seconds: f32,
) -> [f32; 2] {
    if !enabled {
        return [0.0; 2];
    }
    let [dead_x, dead_y, outer_x, outer_y, min_x, min_y, _, _, _] = settings.fields;
    let x = cursor[0] * 2.0 - 1.0;
    let y = -(cursor[1] * 2.0 - 1.0);
    let out = [
        axis(x, dead_x, outer_x, min_x, settings.byte),
        axis(y, dead_y, outer_y, min_y, settings.byte),
    ];
    let mut factor = 1.0;
    if ramp.remaining != 0.0 {
        let next = ramp.remaining - seconds;
        ramp.remaining = if next <= 0.0 { 0.0 } else { next };
        factor = 1.0 - ramp.remaining / ramp.duration;
    }
    out.map(|value| value * factor)
}

/// Pitch auto-level of pointer aim modes 1 and 2 while on foot and not
/// aiming. Returns the new pitch and delay. The slope query `80167d80` is
/// not reconstructed, so the level target is zero.
pub fn auto_level(
    pitch: f32,
    delay: f32,
    look_y: f32,
    move_magnitude: f32,
    seconds: f32,
) -> (f32, f32) {
    if look_y.abs() > LOOK_IDLE {
        return (pitch, AUTO_LEVEL_DELAY);
    }
    if delay <= 0.0 {
        let retained = 0.75f64.powf(f64::from(seconds) * 10.0) as f32;
        return (pitch * retained, delay);
    }
    if move_magnitude > MOVING {
        return (pitch, (delay - seconds).max(0.0));
    }
    (pitch, delay)
}
