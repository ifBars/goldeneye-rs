//! Falls of the live player: air control and landing damage.
use ge_core::movement::{
    body::PathBody,
    fall::{FallOutcome, FallState, LETHAL_THRESHOLD, LandingGates, update},
    math::{Vec4, ZERO},
};

/// Drops up to this height keep the player on foot. The original decides it
/// with a ground probe at the edge; here the player steers until they have
/// fallen this far.
const ON_FOOT_DROP: f32 = 1.25;

pub(super) struct LiveFall {
    state: FallState,
    /// A fall far enough to kill has been reported and has not ended.
    killed: bool,
    damage: Option<f32>,
    landing: Option<Landing>,
}

/// A fall that ended on its feet or worse, for its sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    pub hard: bool,
}

impl Default for LiveFall {
    fn default() -> Self {
        Self {
            state: FallState {
                dt: 0.,
                local_velocity: ZERO,
                angular_velocity: ZERO,
                world_displacement: ZERO,
                angular_displacement: ZERO,
                air_velocity: ZERO,
                recovering: false,
                recovery_timer: 0.,
                fall_distance: 0.,
                field_564: 0.,
                damage_scale: 1.,
            },
            killed: false,
            damage: None,
            landing: None,
        }
    }
}

impl LiveFall {
    /// Movement for this frame while the player is falling and cannot steer.
    pub fn displacement(&self, dt: f32) -> Option<Vec4> {
        self.falling()
            .then(|| self.state.air_velocity.map(|v| v * dt))
    }

    pub fn falling(&self) -> bool {
        self.state.fall_distance > ON_FOOT_DROP
    }

    /// Reads the contacts of the frame's movement. `velocity` is the player's
    /// world velocity, kept once a fall starts.
    pub fn observe(&mut self, body: &PathBody, velocity: Vec4, dt: f32) {
        if !self.falling() {
            self.state.air_velocity = [velocity[0], 0., velocity[2], 0.];
        }
        self.state.dt = dt;
        let gates = LandingGates {
            impact_enabled: true,
            damage_enabled: true,
        };
        let before = self.state.fall_distance;
        match update(&mut self.state, body, gates) {
            FallOutcome::Airborne { .. } => {
                // The original runs this update only in a fall. On foot, a body
                // can lose the ground on a slope and gather vertical speed
                // without going down, so only the real descent counts.
                self.state.fall_distance = (before - velocity[1] * dt).max(0.);
                if self.state.fall_distance > LETHAL_THRESHOLD && !self.killed {
                    self.killed = true;
                    self.damage = Some(1.);
                }
            }
            FallOutcome::Landed {
                heavy_impact: hard,
                damage,
            } => {
                if self.falling() {
                    self.landing = Some(Landing { hard });
                }
                if !self.killed && damage.is_some() {
                    self.damage = damage;
                }
                self.restart();
            }
            FallOutcome::Recovering { .. } => {}
        }
    }

    /// Forgets the current fall, for a player who was moved elsewhere.
    pub fn restart(&mut self) {
        self.state.fall_distance = 0.;
        self.killed = false;
    }

    /// Damage since the last call, as a fraction of full health.
    pub fn take_damage(&mut self) -> Option<f32> {
        self.damage.take()
    }

    /// The landing since the last call. Steps and small drops have none.
    pub fn take_landing(&mut self) -> Option<Landing> {
        self.landing.take()
    }
}

#[cfg(test)]
#[path = "tests/live_fall.rs"]
mod tests;
