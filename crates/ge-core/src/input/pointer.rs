//! Wii Remote pointer cursor filter (`801c9a90`).
//!
//! On the pointer path (dual-analog flag clear) the look reader calls this
//! filter instead of moving the cursor from a stick. The filter smooths the
//! infrared pointer toward the player's cursor, keeps the last pointer when
//! the sensor bar is lost, optionally recentres after an idle limit, and
//! blends the cursor toward the screen centre while recentring or while a
//! gesture hold is active. Its return value is the command's cursor-active
//! byte and its out byte is the command's auto-centred byte.
//!
//! Player fields keep their original offsets in the doc comments. The cursor
//! itself (`+0x50`/`+0x54`) is the look state's cursor and is passed in.
use serde::{Deserialize, Serialize};

/// Seconds for the recentring blend to run from 1 to 0 (`806e94bc`).
pub const RECENTRE_BLEND_SECONDS: f32 = 2.0;
/// Exponent of the recentring ease (`806e94c0`).
pub const RECENTRE_EASE_EXPONENT: f64 = 0.5;
/// Seconds for the gesture-hold blend (`806e94cc`).
pub const GESTURE_BLEND_SECONDS: f32 = f32::from_bits(0x3e99_999a);
/// Exponent of the gesture-hold ease (`806e94d0`).
pub const GESTURE_EASE_EXPONENT: f64 = 1.0;
/// Seconds for the blend back to the live pointer (`806e94c4`).
pub const RETURN_BLEND_SECONDS: f32 = f32::from_bits(0x3e99_999a);
/// Exponent of the return ease (`806e94c8`).
pub const RETURN_EASE_EXPONENT: f64 = 1.0;
/// Screen centre the cursor recentres toward (`806efe64`).
pub const POINTER_CENTRE: f32 = 0.5;

/// Player fields the filter keeps between frames, except the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointerState {
    /// `+0x58/+0x5c`: last smoothed pointer position.
    pub pointer: [f32; 2],
    /// `+0x60/+0x64`: the pointer position before the last valid frame.
    pub previous_pointer: [f32; 2],
    /// `+0x68/+0x6c`: the position recentring and gesture blends start from.
    pub target: [f32; 2],
    /// `+0x70/+0x74`: cursor held by the last recentring or gesture blend.
    pub held: [f32; 2],
    /// `+0x7c`: seconds without a valid pointer (auto-centre timer).
    pub idle: f32,
    /// `+0x80`: gesture hold timer. The action mapper's gesture binding sets
    /// it to 1.0 on some matches (not modelled there); the filter counts it
    /// down.
    pub gesture_hold: f32,
    /// `+0x110`: blend weight between the centre and the pointer.
    pub blend: f32,
}

/// Profile auto-centre settings (profile record `+0x6d` and `+0x5c`, i.e.
/// profile bytes `0x155` and float `0x144`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoCentre {
    pub enabled: bool,
    /// Seconds without a pointer before recentring.
    pub limit: f32,
}

impl AutoCentre {
    /// New-profile values: enabled, 0.25 s.
    pub const PROFILE_DEFAULT: Self = Self {
        enabled: true,
        limit: 0.25,
    };
}

/// Result of the off-screen extrapolation helper (`80190da0` via the
/// actor's `801047f0`). The helper is not reconstructed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Extrapolation {
    /// `801047f0(actor)` returned null: the helper is skipped.
    Unavailable,
    /// The helper's output position.
    Supplied([f32; 2]),
    /// The helper would run but its result is not known.
    Pending,
}

/// Inputs for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointerInputs {
    /// Manager pointer for the player's channel when its valid byte is set,
    /// in screen space (0..1, y down). `None` when the byte is clear.
    pub sample: Option<[f32; 2]>,
    /// Smoothing fraction: field 8 of the actor's turn settings record.
    pub smoothing: f32,
    /// Frame step (`806e9e50`) and time scale (`806e9e64`).
    pub frame_step: f32,
    pub time_scale: f32,
    pub auto_centre: AutoCentre,
    /// Consulted only when the pointer is invalid and the idle timer is not
    /// positive after this frame's update.
    pub extrapolation: Extrapolation,
}

/// The filter's outputs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointerFrame {
    /// New cursor (`+0x50/+0x54`).
    pub cursor: [f32; 2],
    /// Return value: the pointer's valid byte (command `+0x30`).
    pub valid: bool,
    /// Out byte: the idle limit was reached this frame (command `+0x32`).
    pub auto_centred: bool,
    pub state: PointerState,
}

/// Filter result.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PointerOutcome {
    Frame(PointerFrame),
    /// The extrapolation helper was required but pending. `partial` holds the
    /// idle and gesture timers already written; the cursor is not written.
    /// `auto_centred` is the out byte, which the original also stores first.
    Pending {
        partial: PointerState,
        auto_centred: bool,
        valid: bool,
    },
}

/// `x >= hi -> hi`, else `x <= lo -> lo`, else `x` (NaN passes through).
fn clamp_ordered(x: f32, lo: f32, hi: f32) -> f32 {
    if x >= hi {
        hi
    } else if x <= lo {
        lo
    } else {
        x
    }
}

/// `pow(1 - blend, exponent)` with the original's zero-base shortcut, then
/// `clamp(1 - result, 0, 1)`. Uses the host `pow`; bit parity with the
/// original routine (`804a80c4`) is unverified.
fn eased(blend: f32, exponent: f64) -> f32 {
    let base = 1.0 - blend;
    let powered = if base == 0.0 && exponent >= 0.0 {
        0.0
    } else {
        f64::from(base).powf(exponent) as f32
    };
    clamp_ordered(1.0 - powered, 0.0, 1.0)
}

/// Effective frame step: `frame_step * time_scale`, then divided by the time
/// scale again when the scale lies strictly between 0 and 1.
pub fn pointer_frame_step(frame_step: f32, time_scale: f32) -> f32 {
    let mut step = frame_step * time_scale;
    if time_scale > 0.0 && time_scale < 1.0 {
        step *= 1.0 / time_scale;
    }
    step
}

/// Runs the filter for one frame. `cursor` is the player's current cursor.
pub fn filter_pointer(
    cursor: [f32; 2],
    state: PointerState,
    inputs: PointerInputs,
) -> PointerOutcome {
    let valid = inputs.sample.is_some();
    let raw = inputs.sample.unwrap_or(state.pointer);
    let clamped = raw.map(|v| clamp_ordered(v, 0.0, 1.0));
    let s = inputs.smoothing;
    let mut local = [
        cursor[0] + s * (clamped[0] - cursor[0]),
        cursor[1] + s * (clamped[1] - cursor[1]),
    ];
    let step = pointer_frame_step(inputs.frame_step, inputs.time_scale);

    let mut next = state;
    let mut auto_centred = false;
    if !valid && inputs.auto_centre.enabled {
        next.idle += step;
        if next.idle >= inputs.auto_centre.limit {
            next.idle = inputs.auto_centre.limit;
            auto_centred = true;
        }
    } else {
        next.idle = 0.0;
    }
    if next.gesture_hold > 0.0 {
        let remaining = next.gesture_hold - step;
        next.gesture_hold = if remaining >= 0.0 { remaining } else { 0.0 };
    }

    if valid {
        next.previous_pointer = next.pointer;
        next.pointer = local;
        next.target = local;
    } else if next.idle <= 0.0 {
        match inputs.extrapolation {
            Extrapolation::Unavailable => {}
            Extrapolation::Supplied(position) => {
                next.target = position;
                local = position;
            }
            Extrapolation::Pending => {
                return PointerOutcome::Pending {
                    partial: next,
                    auto_centred,
                    valid,
                };
            }
        }
    }

    let towards_centre =
        |weight: f32, from: [f32; 2]| from.map(|v| POINTER_CENTRE + weight * (v - POINTER_CENTRE));
    let cursor = if auto_centred {
        next.blend = clamp_ordered(next.blend - step / RECENTRE_BLEND_SECONDS, 0.0, 1.0);
        let weight = eased(next.blend, RECENTRE_EASE_EXPONENT);
        next.held = towards_centre(weight, next.target);
        next.held
    } else if next.gesture_hold > 0.0 {
        next.blend = clamp_ordered(next.blend - step / GESTURE_BLEND_SECONDS, 0.0, 1.0);
        let weight = eased(next.blend, GESTURE_EASE_EXPONENT);
        next.held = towards_centre(weight, next.target);
        next.held
    } else {
        next.blend = clamp_ordered(next.blend + step / RETURN_BLEND_SECONDS, 0.0, 1.0);
        let weight = eased(next.blend, RETURN_EASE_EXPONENT);
        [
            next.held[0] + weight * (local[0] - next.held[0]),
            next.held[1] + weight * (local[1] - next.held[1]),
        ]
    };
    PointerOutcome::Frame(PointerFrame {
        cursor,
        valid,
        auto_centred,
        state: next,
    })
}
