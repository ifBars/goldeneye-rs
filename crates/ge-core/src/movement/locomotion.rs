//! Input-to-locomotion rules reconstructed from `8010c880`, `8010cec0`,
//! `8010d2a0`, `801314b0` and `80132340`. Static SJBE52 revision-zero
//! evidence. The on-foot update `8010dbe0` clears the root-motion byte
//! (+0x57c), so [`velocity`] is what the player commit moves by while walking.
//!
//! The source has two different bindings that must not be collapsed. The
//! normalized move amount at player +0x99c is the FP slot-one script coordinate
//! and the TP slot-two/three weights. Player +0x9a4 is the TP slot-two/three
//! script coordinate. The secondary mode at player +0x710 independently gates
//! the +0x9a0 coordinate on slots zero and one.
use super::stick::Intake;
use crate::animation::rotation;
use anyhow::{Result, ensure};

const HALF: f32 = 0.5;
const MOVE_MAX: f32 = 0.5;
const DIRECTION_LOW_ENTER: f32 = f32::from_bits(0x3ea8_f5c3);
const DIRECTION_HIGH_ENTER: f32 = f32::from_bits(0x3f51_eb85);
const DIRECTION_LOW_EXIT: f32 = f32::from_bits(0x3eae_147b);
const DIRECTION_HIGH_EXIT: f32 = f32::from_bits(0x3f54_7ae1);
const DIRECTION_EPSILON: f32 = f32::from_bits(0x3a83_126f);
const SPEED_EPSILON: f32 = f32::from_bits(0x3a83_126f);
const LATERAL_EPSILON: f32 = f32::from_bits(0x3400_0000);
/// `8010c290(..., 0)` second output: the reciprocal of the 7.5 look gain.
const INVERSE_LOOK_GAIN: f32 = f32::from_bits(0x3e08_8889);
const TURN_SCALE: f32 = f32::from_bits(0x3e4c_cccd);
const LATERAL_SCALE: f32 = f32::from_bits(0x3ecc_cccd);

pub const MODE_STAND_POSITIVE: u32 = 0x0900_071e;
pub const MODE_STAND_NEGATIVE: u32 = 0x0900_071f;
pub const MODE_CROUCH_NEGATIVE: u32 = 0x0900_0720;
pub const MODE_CROUCH_POSITIVE: u32 = 0x0900_0721;
pub const MODE_CROUCH_AIM_POSITIVE: u32 = 0x0900_0cf7;
pub const MODE_CROUCH_AIM_NEGATIVE: u32 = 0x0900_0cf8;
pub const MODE_SECONDARY_FREE: u32 = 0x0900_0765;
pub const MODE_SECONDARY_AIM: u32 = 0x0900_07a7;

/// Persistent player fields read and updated by the parameter path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    /// Player +0xc74, approached move magnitude.
    pub approached_magnitude: f32,
    /// Player +0xc78, low-speed turn contribution.
    pub low_speed_turn: f32,
    /// Player +0x9a4, retained when the derived direction is too small.
    pub direction_coordinate: f32,
    /// Signed player byte +0xc7c, retained in the hysteresis bands.
    pub direction_latch: i8,
}

/// Per-tick facts supplied by owners outside this reconstruction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Context {
    /// Player +0x578.
    pub dt: f32,
    /// First output of `8010c290(..., 1)`, including stance/aim modifiers.
    pub speed_factor: f32,
    /// Player +0x97c.
    pub yaw_velocity: f32,
    /// The X turn rate of `8010cec0`: settings field 6 times 0.4125.
    pub turn_rate: f32,
    /// Player +0xe58: skip the ordinary [0, 0.5] move clamp.
    pub unclamped_move: bool,
    /// Player +0xc54.
    pub crouched: bool,
    /// Player +0xd00.
    pub aiming: bool,
    /// Player +0xd01. Its wider semantic owner is not yet reconstructed; in
    /// `8010d2a0` it selects the crouch+aim locomotion pair.
    pub crouch_aim_variant: bool,
    /// Player +0xec4, used to lower FP slot zero's upper coordinate bound from
    /// one toward 0.5.
    pub first_person_lateral_scale: f32,
    /// Actual current player +0x710. This is supplied rather than inferred
    /// from movement because its action submission is independent.
    pub secondary_mode: u32,
}

/// Player parameters written by `8010c880` and `8010cec0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parameters {
    /// Player +0x968..+0x974.
    pub local_velocity: [f32; 4],
    /// Player +0x99c: normalized movement/turn amount.
    pub speed_coordinate: f32,
    /// Player +0x9a0: secondary lateral coordinate.
    pub lateral_coordinate: f32,
    /// Player +0x9a4: normalized direction coordinate.
    pub direction_coordinate: f32,
}

/// Writes made to one animator's four physical slots. Coordinates represent
/// `801017e0` writing through the script child +0x60 pointee.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimatorBinding {
    pub weights: [Option<f32>; 4],
    pub coordinates: [Option<f32>; 4],
}

impl AnimatorBinding {
    const EMPTY: Self = Self {
        weights: [None; 4],
        coordinates: [None; 4],
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub state: State,
    pub parameters: Parameters,
    /// Primary action selected by `8010d2a0` for player +0x70c.
    pub primary_mode: u32,
    pub first_person: AnimatorBinding,
    pub third_person: AnimatorBinding,
}

/// Generic secondary action chosen by `8010d370`/`8010d450`. The caller still
/// owns action remapping and the write to player +0x710.
pub const fn secondary_mode_for_aim(aiming: bool) -> u32 {
    if aiming {
        MODE_SECONDARY_AIM
    } else {
        MODE_SECONDARY_FREE
    }
}

/// One source-shaped transition from the command intake's pair-B polar values
/// through the locomotion animation parameters and physical-slot bindings.
pub fn tick(state: State, intake: &Intake, context: Context) -> Result<Tick> {
    ensure!(
        context.first_person_lateral_scale.is_finite(),
        "unsupported nonfinite locomotion scale"
    );
    let approached = velocity(state.approached_magnitude, intake, context)?;
    let (state, parameters) = parameters(
        State {
            approached_magnitude: approached.approached_magnitude,
            ..state
        },
        approached.local_velocity,
        context,
    )?;
    let (primary_mode, direction_latch) = select_primary_mode(
        parameters.direction_coordinate,
        state.direction_latch,
        context.crouched,
        context.crouched && context.aiming && context.crouch_aim_variant,
    )?;
    let (first_person, third_person) = bindings(
        primary_mode,
        context.secondary_mode,
        parameters,
        context.first_person_lateral_scale,
    );
    Ok(Tick {
        state: State {
            direction_latch,
            ..state
        },
        parameters,
        primary_mode,
        first_person,
        third_person,
    })
}

/// The velocity `8010c880` writes at player +0x968 and the approached move
/// magnitude it keeps at +0xc74.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Velocity {
    pub approached_magnitude: f32,
    pub local_velocity: [f32; 4],
}

/// The move half of `8010c880`. `approached_magnitude` is the previous +0xc74.
pub fn velocity(approached_magnitude: f32, intake: &Intake, context: Context) -> Result<Velocity> {
    ensure!(
        context.dt.is_finite() && context.dt >= 0.0,
        "unsupported locomotion dt"
    );
    ensure!(
        context.speed_factor.is_finite() && approached_magnitude.is_finite(),
        "unsupported nonfinite locomotion scale"
    );
    let polar = intake.movement_polar;
    ensure!(
        polar.angle.is_finite() && polar.magnitude.is_finite(),
        "unsupported nonfinite movement polar"
    );
    let target = if context.unclamped_move {
        polar.magnitude
    } else {
        polar.magnitude.clamp(0.0, MOVE_MAX)
    };
    let approached_magnitude = approach(approached_magnitude, target, context.dt);
    let angle = polar.angle - std::f32::consts::FRAC_PI_2;
    let (sine, cosine) = rotation::sin_cos(angle)?;
    let scaled = approached_magnitude * context.speed_factor;
    Ok(Velocity {
        approached_magnitude,
        local_velocity: [cosine * scaled, 0.0, -sine * scaled, 0.0],
    })
}

/// `8010cec0`: the animation parameters for the current local velocity. It
/// runs once in the player think stage and again in the handler update after
/// the commit re-expressed the velocity. It overwrites +0xc74 with the
/// normalized speed and keeps the direction latch for [`select_primary_mode`].
pub fn parameters(
    state: State,
    local_velocity: [f32; 4],
    context: Context,
) -> Result<(State, Parameters)> {
    ensure!(
        context.speed_factor.is_finite()
            && context.yaw_velocity.is_finite()
            && context.turn_rate.is_finite()
            && local_velocity.iter().all(|v| v.is_finite()),
        "unsupported nonfinite locomotion scale"
    );
    ensure!(
        state.low_speed_turn.is_finite() && state.direction_coordinate.is_finite(),
        "unsupported nonfinite locomotion state"
    );
    // `8010c290(..., 0)` returns the reciprocal of the speed factor.
    let inverse_speed = reciprocal_or_zero(context.speed_factor);
    let normalized_x = local_velocity[0] * inverse_speed;
    let normalized_z = local_velocity[2] * inverse_speed;
    let mut normalized_speed =
        (local_velocity[0] * local_velocity[0] + local_velocity[2] * local_velocity[2]).sqrt();
    if normalized_speed.abs() < SPEED_EPSILON {
        normalized_speed = 0.0;
    }
    normalized_speed = (normalized_speed * inverse_speed).clamp(0.0, 1.0);

    let low_speed_target = f32::from(normalized_speed < HALF);
    let low_speed_turn = approach(state.low_speed_turn, low_speed_target, context.dt);
    let turn = context.yaw_velocity
        * reciprocal_or_zero(context.turn_rate)
        * INVERSE_LOOK_GAIN
        * TURN_SCALE;
    let turn_contribution = low_speed_turn * turn.abs();
    let speed_coordinate = (normalized_speed + turn_contribution).clamp(0.0, 1.0);
    let lateral_squared = (normalized_x * LATERAL_SCALE).powi(2) + normalized_z.powi(2);
    let lateral_length = if lateral_squared > LATERAL_EPSILON {
        lateral_squared.sqrt()
    } else {
        0.0
    };
    let lateral_coordinate =
        ((lateral_length + turn_contribution * LATERAL_SCALE).clamp(0.0, 1.0) * HALF) + HALF;

    let direction_x = normalized_x + turn * low_speed_turn;
    let direction_z = normalized_z;
    let direction_coordinate =
        if direction_x * direction_x + direction_z * direction_z > DIRECTION_EPSILON {
            (std::f32::consts::PI + direction_x.atan2(direction_z)) / std::f32::consts::TAU
        } else {
            state.direction_coordinate
        };
    ensure!(
        lateral_length.is_finite()
            && lateral_coordinate.is_finite()
            && direction_coordinate.is_finite(),
        "locomotion parameter overflow"
    );
    Ok((
        State {
            approached_magnitude: normalized_speed,
            low_speed_turn,
            direction_coordinate,
            direction_latch: state.direction_latch,
        },
        Parameters {
            local_velocity,
            speed_coordinate,
            lateral_coordinate,
            direction_coordinate,
        },
    ))
}

/// Direction hysteresis and stance mode selection from `8010d2a0`.
#[allow(clippy::manual_range_contains)] // Preserve the source's ordered low-then-high compares.
pub fn select_primary_mode(
    coordinate: f32,
    previous_latch: i8,
    crouched: bool,
    crouch_aim_variant: bool,
) -> Result<(u32, i8)> {
    ensure!(
        coordinate.is_finite(),
        "unsupported nonfinite direction coordinate"
    );
    let latch = if coordinate > DIRECTION_LOW_ENTER && coordinate < DIRECTION_HIGH_ENTER {
        1
    } else if coordinate < DIRECTION_LOW_EXIT || coordinate > DIRECTION_HIGH_EXIT {
        -1
    } else {
        previous_latch
    };
    let positive = latch > 0;
    let mode = if crouch_aim_variant {
        if positive {
            MODE_CROUCH_AIM_POSITIVE
        } else {
            MODE_CROUCH_AIM_NEGATIVE
        }
    } else if crouched {
        if positive {
            MODE_CROUCH_POSITIVE
        } else {
            MODE_CROUCH_NEGATIVE
        }
    } else if positive {
        MODE_STAND_POSITIVE
    } else {
        MODE_STAND_NEGATIVE
    };
    Ok((mode, latch))
}

/// `801314b0` (FP) and `80132340` (TP) physical-slot writes.
fn bindings(
    primary_mode: u32,
    secondary_mode: u32,
    parameters: Parameters,
    first_person_lateral_scale: f32,
) -> (AnimatorBinding, AnimatorBinding) {
    let mut fp = AnimatorBinding::EMPTY;
    let mut tp = AnimatorBinding::EMPTY;
    if matches!(
        primary_mode,
        MODE_STAND_POSITIVE
            | MODE_STAND_NEGATIVE
            | MODE_CROUCH_NEGATIVE
            | MODE_CROUCH_POSITIVE
            | MODE_CROUCH_AIM_POSITIVE
            | MODE_CROUCH_AIM_NEGATIVE
    ) {
        fp.weights[1] = Some(1.0);
        fp.coordinates[1] = Some(parameters.speed_coordinate);
        tp.coordinates[2] = Some(parameters.direction_coordinate);
        tp.coordinates[3] = Some(parameters.direction_coordinate);
        if matches!(
            primary_mode,
            MODE_CROUCH_AIM_POSITIVE | MODE_CROUCH_AIM_NEGATIVE
        ) {
            tp.weights[2] = Some(parameters.speed_coordinate);
            tp.weights[3] = Some(0.0);
        } else {
            tp.weights[2] = Some(parameters.speed_coordinate.min(HALF) * 2.0);
            tp.weights[3] = Some((parameters.speed_coordinate - HALF).max(0.0) * 2.0);
        }
    }
    if matches!(secondary_mode, MODE_SECONDARY_FREE | MODE_SECONDARY_AIM) {
        let upper = 1.0 + first_person_lateral_scale * (0.5 - 1.0);
        fp.coordinates[0] = Some(parameters.lateral_coordinate.min(upper).max(0.0));
        tp.coordinates[0] = Some(parameters.lateral_coordinate);
        tp.coordinates[1] = Some(parameters.lateral_coordinate);
    }
    (fp, tp)
}

fn approach(current: f32, target: f32, dt: f32) -> f32 {
    let retained = (0.5f64).powf(10.0 * f64::from(dt)) as f32;
    target + (current - target) * retained
}

fn reciprocal_or_zero(value: f32) -> f32 {
    if value == 0.0 { 0.0 } else { 1.0 / value }
}
