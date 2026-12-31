//! How steady a player's gun is, from 0 to 1. It opens and closes the reticle
//! and spreads the shots.
use serde::Serialize;

/// How fast steadiness follows the move stick, per second.
const STEADY_RATE: f32 = 1.85;
/// Widest angle of a shot from its aim line with no accuracy, in radians.
const WIDEST: f32 = 0.2705;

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
    /// Seconds at rest until a shot goes exactly where the player aims.
    pub settle_seconds: f32,
}

impl Steadiness {
    pub(super) fn usable(&self) -> bool {
        self.numbers()
            .iter()
            .all(|value| value.is_finite() && *value >= 0.)
    }

    /// The numbers part of the way from this stance to `other`.
    pub fn blend(&self, other: &Self, amount: f32) -> Self {
        let (from, to) = (self.numbers(), other.numbers());
        let [still, moving, kick, recovery_seconds, settle_seconds] =
            std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount);
        Self {
            still,
            moving,
            kick,
            recovery_seconds,
            settle_seconds,
        }
    }

    /// The numbers with both accuracies times `factor`, as for a crouched
    /// player.
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            still: self.still * factor,
            moving: self.moving * factor,
            ..self
        }
    }

    const fn numbers(&self) -> [f32; 5] {
        [
            self.still,
            self.moving,
            self.kick,
            self.recovery_seconds,
            self.settle_seconds,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Accuracy {
    steady: f32,
    recovered: f32,
    /// 1 on a shot or while walking, 0 once settled.
    unsettled: f32,
}

impl Default for Accuracy {
    fn default() -> Self {
        Self {
            steady: 1.,
            recovered: 1.,
            unsettled: 0.,
        }
    }
}

impl Accuracy {
    /// Advances one frame. `push` is how far the move stick is pushed, from 0
    /// to 1; a player who is not walking normally, as in a fall, passes 1.
    pub fn step(&mut self, gun: &Steadiness, push: f32, fired: bool, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        let push = if push.is_finite() {
            push.clamp(0., 1.)
        } else {
            1.
        };
        let share = |seconds: f32| if seconds > 0. { dt / seconds } else { 1. };
        let most = STEADY_RATE * dt;
        self.steady += (1. - push - self.steady).clamp(-most, most);
        self.recovered = if fired {
            self.recovered - gun.kick
        } else {
            self.recovered + share(gun.recovery_seconds)
        }
        .clamp(0., 1.);
        self.unsettled = if fired || push > 0. {
            1.
        } else {
            (self.unsettled - share(gun.settle_seconds)).max(0.)
        };
    }

    /// What the reticle shows.
    pub fn value(&self, gun: &Steadiness) -> f32 {
        (gun.moving + (gun.still - gun.moving) * self.steady * self.recovered).clamp(0., 1.)
    }

    /// Widest angle between the aim line and a shot leaving now, in radians.
    /// The reticle can stay open after the gun has settled.
    pub fn spread(&self, gun: &Steadiness) -> f32 {
        self.unsettled * (1. - self.value(gun)) * WIDEST
    }
}

/// Turns a unit direction away from itself by a share of `spread`, towards any
/// side. Both draws run from 0 to 1. The share is even in angle, not in area,
/// so shots bunch near the aim line.
pub fn scatter(direction: [f32; 3], spread: f32, draws: [f32; 2]) -> [f32; 3] {
    let angle = spread * draws[0];
    if angle == 0. {
        return direction;
    }
    let [x, y, z] = direction;
    // Two unit vectors across the aim line; `flat` is 0 straight up or down.
    let flat = x.hypot(z);
    let right = if flat > 1e-6 {
        [z / flat, 0., -x / flat]
    } else {
        [1., 0., 0.]
    };
    let up = [
        y * right[2] - z * right[1],
        z * right[0] - x * right[2],
        x * right[1] - y * right[0],
    ];
    let (side, height) = (draws[1] * std::f32::consts::TAU).sin_cos();
    std::array::from_fn(|i| {
        direction[i] * angle.cos() + (right[i] * side + up[i] * height) * angle.sin()
    })
}
