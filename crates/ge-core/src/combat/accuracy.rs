//! How steady a player's gun is, from 0 to 1. It opens and closes the reticle.
use serde::Serialize;

/// How fast steadiness follows the move stick, per second.
const STEADY_RATE: f32 = 1.85;

/// One stance's numbers of a weapon.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Steadiness {
    /// Accuracy at rest.
    pub still: f32,
    /// Accuracy at a run, and the floor after quick shots.
    pub moving: f32,
    /// Recovery lost with each shot.
    pub kick: f32,
    /// Seconds to recover fully.
    pub recovery_seconds: f32,
}

impl Steadiness {
    pub(super) fn usable(&self) -> bool {
        [self.still, self.moving, self.kick]
            .iter()
            .all(|value| (0. ..=1.).contains(value))
            && self.recovery_seconds.is_finite()
            && self.recovery_seconds >= 0.
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Accuracy {
    steady: f32,
    recovered: f32,
}

impl Default for Accuracy {
    fn default() -> Self {
        Self {
            steady: 1.,
            recovered: 1.,
        }
    }
}

impl Accuracy {
    /// Advances one frame. `push` is how far the move stick is pushed, from 0
    /// to 1; a player who is not walking normally, as in a fall, passes 1.
    pub fn step(&mut self, gun: &Steadiness, push: f32, fired: bool, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        let push = if push.is_finite() { push } else { 1. };
        let target = 1. - push.clamp(0., 1.);
        let most = STEADY_RATE * dt;
        self.steady += (target - self.steady).clamp(-most, most);
        self.recovered = if fired {
            (self.recovered - gun.kick).max(0.)
        } else if gun.recovery_seconds > 0. {
            (self.recovered + dt / gun.recovery_seconds).min(1.)
        } else {
            1.
        };
    }

    pub fn value(&self, gun: &Steadiness) -> f32 {
        gun.moving + (gun.still - gun.moving) * self.steady * self.recovered
    }
}
