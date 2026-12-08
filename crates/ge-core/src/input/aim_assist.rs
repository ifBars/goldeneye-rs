//! Yaw-rate helper (`8010c420`) and the yaw part of the turn update
//! (`8010c880`).
//!
//! The turn update builds a yaw input from the command look x, then calls
//! the helper with the turn rate pair. The helper:
//!
//! 1. Steers yaw toward the actor's current target when the target lies in a
//!    horizontal distance band and the actor is aiming (an assist rate).
//! 2. Blends a per-actor weight toward 1 while a target is in band and
//!    toward 0 otherwise, and scales both turn rates by
//!    `1 + weight * (factor - 1)`; the factor is lower while not aiming.
//!
//! The update then cancels an assist that opposes the player's yaw input
//! and stores `yaw_rate = yaw_input * rate_x + assist` at actor `+0x97c`.
//! Pitch uses the helper's scaled `rate_y` (see `turn::step_pitch`).
use super::turn::wrap_pitch;
use serde::{Deserialize, Serialize};

/// Target band lower distance (`806e95c8`).
pub const ASSIST_NEAR: f32 = 5.5;
/// Target band upper distance (`806e95cc`).
pub const ASSIST_FAR: f32 = 25.0;
/// Assist turn limit at the far edge, degrees (`806e95d0`).
pub const ASSIST_FAR_DEGREES: f32 = 1.0;
/// Assist turn limit at the near edge, degrees (`806e95d4`).
pub const ASSIST_NEAR_DEGREES: f32 = 20.0;
/// Degrees-to-radians factor (`806eec3c`).
pub const DEGREES_TO_RADIANS: f32 = f32::from_bits(0x3c8e_fa35);
/// Rate factor at full weight while not aiming (`806e95c0`).
pub const UNAIMED_RATE_FACTOR: f32 = f32::from_bits(0x3ecc_cccd);
/// Rate factor at full weight while aiming (`806e95c4`).
pub const AIMED_RATE_FACTOR: f32 = f32::from_bits(0x3f26_6666);
/// Weight approach speed per second (`806eec40`).
pub const WEIGHT_APPROACH_RATE: f32 = 8.0;
/// Below this length the target direction is not normalised (`806eec28`).
pub const DIRECTION_EPSILON: f32 = f32::from_bits(0x3727_c5ac);
/// Assist/input sign test threshold (`806eec48`).
pub const OPPOSITION_EPSILON: f32 = f32::from_bits(0x3586_37bd);

/// Moves `current` toward `target` by `rate * step`, landing on the target
/// when the step covers the gap (`80104a60`).
pub fn approach(current: f32, target: f32, rate: f32, step: f32) -> f32 {
    let gap = target - current;
    let delta = rate * step;
    if delta >= gap.abs() {
        target
    } else if gap >= 0.0 {
        current + delta
    } else {
        current - delta
    }
}

/// Inputs to the helper. Actor predicates the helper calls first are
/// supplied by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AssistInputs {
    /// `80107960(actor)`: when false the helper returns at once.
    pub first_gate: bool,
    /// `8014c010(actor, 0)`: when false the helper returns at once.
    pub second_gate: bool,
    /// Target position (`+0xd84`) when the target flag (`+0xd80`) is set.
    pub target: Option<[f32; 3]>,
    /// Actor position (`(actor+4)->+0xf8`).
    pub position: [f32; 3],
    /// Actor yaw (`(actor+4)->+0xdc`).
    pub yaw: f32,
    /// Aim byte `+0xd00`.
    pub aiming: bool,
    /// Assist strength `+0x564`.
    pub strength: f32,
    /// Actor frame step `+0x578`.
    pub frame_step: f32,
}

/// Helper outputs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AssistResult {
    /// Rate pair after scaling (unchanged when a gate failed).
    pub rate: [f32; 2],
    /// Assist yaw rate; zero unless computed.
    pub assist: f32,
    /// New weight (`+0xef4`); `None` when a gate failed and it was not
    /// touched.
    pub weight: Option<f32>,
    /// Return value: a target was in band.
    pub in_band: bool,
}

/// Runs the helper. `weight` is the actor's current `+0xef4`.
///
/// The horizontal distance uses the host square root; the original uses a
/// reciprocal-root estimate plus one Newton step, so values near the band
/// edges may differ (unverified). Angles use the host `atan2` and `fmod`.
pub fn assist(rate: [f32; 2], weight: f32, inputs: AssistInputs) -> AssistResult {
    let gated = AssistResult {
        rate,
        assist: 0.0,
        weight: None,
        in_band: false,
    };
    if !inputs.first_gate || !inputs.second_gate {
        return gated;
    }
    let mut assist = 0.0;
    let mut in_band = false;
    if let Some(target) = inputs.target {
        let mut d = [
            target[0] - inputs.position[0],
            0.0,
            target[2] - inputs.position[2],
        ];
        let squared = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let distance = if squared == 0.0 { 0.0 } else { squared.sqrt() };
        if distance > DIRECTION_EPSILON {
            let inverse = 1.0 / distance;
            d = d.map(|v| v * inverse);
        }
        // The original rejects only ordered `<` near and `>` far results, so
        // an unordered (NaN) distance stays in band.
        let below = distance.partial_cmp(&ASSIST_NEAR) == Some(std::cmp::Ordering::Less);
        let above = distance.partial_cmp(&ASSIST_FAR) == Some(std::cmp::Ordering::Greater);
        if !below && !above {
            in_band = true;
            if inputs.aiming && inputs.strength > 0.0 {
                let desired = f64::from(d[0]).atan2(f64::from(d[2])) as f32;
                let current = wrap_pitch(inputs.yaw);
                let desired = wrap_pitch(desired);
                let diff = wrap_pitch(desired - current);
                let far = DEGREES_TO_RADIANS * ASSIST_FAR_DEGREES;
                let near = DEGREES_TO_RADIANS * ASSIST_NEAR_DEGREES;
                let mut limit = far;
                if ASSIST_NEAR != ASSIST_FAR && far != near {
                    let t = (distance - ASSIST_NEAR) / (ASSIST_FAR - ASSIST_NEAR);
                    limit = near + t * (far - near);
                }
                limit *= inputs.frame_step * inputs.strength;
                if diff < 0.0 {
                    limit = -limit;
                }
                if limit.abs() > diff.abs() {
                    limit = diff;
                }
                if inputs.frame_step != 0.0 {
                    assist = limit / inputs.frame_step;
                }
            }
        }
    }
    let weight = approach(
        weight,
        if in_band { 1.0 } else { 0.0 },
        WEIGHT_APPROACH_RATE,
        inputs.frame_step,
    );
    let factor = if inputs.aiming {
        AIMED_RATE_FACTOR
    } else {
        UNAIMED_RATE_FACTOR
    };
    let scale = 1.0 + weight * (factor - 1.0);
    AssistResult {
        rate: [rate[0] * scale, rate[1] * scale],
        assist,
        weight: Some(weight),
        in_band,
    }
}

/// Yaw outputs of the turn update.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct YawStep {
    /// `+0x97c`: yaw rate stored for the actor.
    pub yaw_rate: f32,
    /// Rate pair the pitch step uses (the helper's scaled pair).
    pub pitch_rate: [f32; 2],
    pub assist: AssistResult,
}

/// The yaw section of the turn update. `yaw_input` is
/// [`super::yaw_input`]; `rate` is [`super::turn_rate`]. When the helper's
/// assist opposes a non-negligible input, the assist is dropped and the
/// unscaled rate is used for yaw. Pitch keeps the scaled rate.
pub fn yaw_step(yaw_input: f32, rate: [f32; 2], weight: f32, inputs: AssistInputs) -> YawStep {
    let result = assist(rate, weight, inputs);
    let mut assist = result.assist;
    let mut yaw_rate_pair = result.rate;
    if (assist > OPPOSITION_EPSILON && yaw_input < -OPPOSITION_EPSILON)
        || (assist < -OPPOSITION_EPSILON && yaw_input > OPPOSITION_EPSILON)
    {
        assist = 0.0;
        yaw_rate_pair = rate;
    }
    let product = yaw_input * yaw_rate_pair[0];
    YawStep {
        yaw_rate: product + assist,
        pitch_rate: result.rate,
        assist: AssistResult { assist, ..result },
    }
}
