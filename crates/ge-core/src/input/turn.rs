//! Actor pitch step from the command look vector.
//!
//! The actor turn update has several modes chosen by helpers that are not yet
//! read. This module reproduces only the pitch arithmetic of the branch that
//! integrates look directly. Yaw is reported as its pre-helper input; the
//! helper that turns it into a yaw rate is unresolved.
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Look gain returned by the gain helper for the player path.
pub const LOOK_GAIN: f32 = 7.5;
/// Per-axis rate scale applied on one branch of the rate provider. The
/// condition selecting it is unresolved.
pub const ALTERNATE_RATE_SCALE: [f32; 2] =
    [f32::from_bits(0x3ed3_3333), f32::from_bits(0x3f05_c28f)];
const TWO_PI: f32 = f32::from_bits(0x40c9_0fdb);
/// Wrap period passed to the remainder routine: a double whose value is the
/// single-precision 2*pi (`0x401921fb_60000000`), not the exact double.
pub const TWO_PI_F64: f64 = f64::from_bits(0x4019_21fb_6000_0000);

/// Inputs to one pitch step. Rate and limits come from actor helpers that
/// the caller must supply; none is defaulted.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PitchStep {
    /// Current pitch (radians).
    pub pitch: f32,
    /// Command look y (y up).
    pub look_y: f32,
    /// Vertical rate from the actor's rate provider.
    pub rate_y: f32,
    pub gain: f32,
    /// Actor scalar multiplied into the step.
    pub actor_scale: f32,
    /// True when the actor's turn gate blocks look input.
    pub gated: bool,
    /// `(lower, upper)` from the actor's pitch-limit helpers.
    pub limits: [f32; 2],
}

/// Wraps an angle into the open period when its magnitude reaches pi.
pub fn wrap_pitch(pitch: f32) -> f32 {
    if pitch.abs() < PI {
        return pitch;
    }
    let r = (f64::from(pitch) % TWO_PI_F64) as f32;
    if r.abs() < PI {
        r
    } else if pitch >= 0.0 {
        r - TWO_PI
    } else {
        TWO_PI + r
    }
}

/// Applies the step: accumulate, wrap, then clamp (upper checked first).
pub fn step_pitch(step: PitchStep) -> f32 {
    let gate = if step.gated { 0.0 } else { 1.0 };
    let delta = gate * (step.actor_scale * (step.gain * (-step.look_y * step.rate_y)));
    let wrapped = wrap_pitch(step.pitch + delta);
    let [lower, upper] = step.limits;
    if wrapped >= upper {
        upper
    } else if wrapped <= lower {
        lower
    } else {
        wrapped
    }
}

/// The yaw input before the unresolved yaw helper:
/// `gate * look_x * gain + actor_bias * gain`.
pub fn yaw_input(look_x: f32, actor_bias: f32, gain: f32, gated: bool) -> f32 {
    let gate = if gated { 0.0 } else { 1.0 };
    gate * (look_x * gain) + actor_bias * gain
}
