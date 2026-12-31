//! Hitting another player with the gun.
//!
//! The time a swing can land and its damage come from a static read of the
//! original. It tests a shape on the arm whose size is not known, so the reach
//! and the angle here are authored, and so is one recovery time for every gun.

/// The swing can land between these times after the press.
const LIVE_SECONDS: std::ops::RangeInclusive<f32> = 0.2..=0.434;
const SWING_SECONDS: f32 = 0.7;
/// Between the players' feet, sideways and in height. The original's gun shows
/// up to a unit in front of the camera, and the victim's body adds its width.
const REACH: f32 = 1.5;
/// Cosine of the widest angle between the view and the victim.
const FACING: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Full health: a swing that lands kills.
pub const MELEE_DAMAGE: f32 = 1.;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Melee {
    /// Seconds since the press, and whether the swing has landed.
    swing: Option<(f32, bool)>,
}

impl Melee {
    pub fn start(&mut self) {
        self.swing = Some((0., false));
    }

    pub fn swinging(&self) -> bool {
        self.swing.is_some()
    }

    /// Advances one frame. Returns whether the swing just ended.
    pub fn step(&mut self, dt: f32) -> bool {
        let Some((elapsed, _)) = &mut self.swing else {
            return false;
        };
        *elapsed += if dt.is_finite() { dt.max(0.) } else { 0. };
        let over = *elapsed >= SWING_SECONDS;
        if over {
            self.swing = None;
        }
        over
    }

    /// The swing hits whoever is in reach now.
    pub fn live(&self) -> bool {
        self.swing
            .is_some_and(|(elapsed, landed)| !landed && LIVE_SECONDS.contains(&elapsed))
    }

    /// One swing lands once.
    pub fn land(&mut self) {
        if let Some((_, landed)) = &mut self.swing {
            *landed = true;
        }
    }
}

/// Whether a player at `feet` facing the unit `direction` reaches one at
/// `target`. Walls are the caller's to test.
pub fn in_melee_reach(feet: [f32; 3], direction: [f32; 3], target: [f32; 3]) -> bool {
    let [x, y, z]: [f32; 3] = std::array::from_fn(|i| target[i] - feet[i]);
    let distance = x.hypot(z);
    if distance > REACH || y.abs() > REACH {
        return false;
    }
    let ahead = direction[0].hypot(direction[2]);
    // Bodies that overlap have no direction between them.
    distance < 1e-3
        || ahead < 1e-3
        || (x * direction[0] + z * direction[2]) >= FACING * distance * ahead
}
