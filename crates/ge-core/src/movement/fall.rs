//! Arithmetic subset of the airborne/landing update 80121500, reached from
//! PlayerNew +0x16c (80131750). Landing side effects (sounds, damage virtual,
//! collision probe, mode and animation selection) are returned as requests,
//! never performed or assumed here.
use super::body::{CONTACT_GROUND, PathBody};
use super::math::{self, Vec4, ZERO};

const IMPACT_THRESHOLD: f32 = 2.0;
const DAMAGE_FACTOR: f32 = f32::from_bits(0x3dcc_cccd); // 0.1
pub const LETHAL_THRESHOLD: f32 = 40.0;

#[derive(Debug, Clone, PartialEq)]
pub struct FallState {
    /// +0x578
    pub dt: f32,
    /// +0x968 / +0x978, cleared by the prefix.
    pub local_velocity: Vec4,
    pub angular_velocity: Vec4,
    /// +0x590 / +0x5a0 displacement outputs for the next commit.
    pub world_displacement: Vec4,
    pub angular_displacement: Vec4,
    /// +0xe78 airborne world velocity.
    pub air_velocity: Vec4,
    /// +0xe88 landing recovery active.
    pub recovering: bool,
    /// +0xe8c landing recovery timer.
    pub recovery_timer: f32,
    /// +0xe90 accumulated fall distance.
    pub fall_distance: f32,
    /// +0x564, the raw move stick magnitude; any push also ends recovery.
    pub field_564: f32,
    /// +0x3ac fall-damage scale.
    pub damage_scale: f32,
}

/// Inputs the source reads from globals for the landing branch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandingGates {
    /// Byte r13-0x5503 (stored from 801065a0 by the player tick).
    pub impact_enabled: bool,
    /// Word 805d5470.
    pub damage_enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FallOutcome {
    Airborne {
        /// e90 > 40.0 requests 80110170 (meaning unverified).
        lethal_request: bool,
    },
    /// Grounded with no recovery active. The caller owns the remaining source
    /// sequence from 801215c0 onward (land sound 0x2d7076fd first).
    Landed {
        /// Second sound 0x2d7085a9 when impact is enabled and e90 > 2.0.
        heavy_impact: bool,
        /// Amount passed to virtual +0x128 when the damage gate is also set.
        damage: Option<f32>,
    },
    Recovering {
        /// Timer reached <= 0, or +0x564 is not 0.0; the caller owns the
        /// expiry sequence at 801219bc.
        expired: bool,
        lethal_request: bool,
    },
}

/// Source 80121500 without its first call (8010c880, unresolved), which the
/// caller must run first.
pub fn update(state: &mut FallState, body: &PathBody, gates: LandingGates) -> FallOutcome {
    state.angular_displacement = math::scale(state.angular_velocity, state.dt);
    state.local_velocity = ZERO;
    state.angular_velocity = ZERO;
    if state.recovering {
        state.recovery_timer -= state.dt;
        let expired = state.recovery_timer <= 0. || state.field_564 != 0.;
        return FallOutcome::Recovering {
            expired,
            lethal_request: state.fall_distance > LETHAL_THRESHOLD,
        };
    }
    if body.contact & CONTACT_GROUND == 0 {
        state.world_displacement = math::scale(state.air_velocity, state.dt);
        state.fall_distance += (state.dt * body.vertical_speed).abs();
        return FallOutcome::Airborne {
            lethal_request: state.fall_distance > LETHAL_THRESHOLD,
        };
    }
    let heavy_impact = gates.impact_enabled && state.fall_distance > IMPACT_THRESHOLD;
    let damage = (heavy_impact && gates.damage_enabled)
        .then_some(DAMAGE_FACTOR * (state.fall_distance - IMPACT_THRESHOLD) * state.damage_scale);
    FallOutcome::Landed {
        heavy_impact,
        damage,
    }
}
