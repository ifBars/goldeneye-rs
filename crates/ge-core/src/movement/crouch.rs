//! Crouching: the toggle and how far the view has gone down.

/// Seconds before crouch can toggle again.
const TOGGLE_SECONDS: f32 = 0.25;
/// How far the view drops at full crouch.
const VIEW_DROP: f32 = 0.66;
/// Share of the remaining way left after a tenth of a second.
const DOWN_REMAINDER: f32 = 1. / 6.;
const UP_REMAINDER: f32 = 0.5;
/// Height and width of a crouched body. Standing it is 1.65 by 1.
pub const CROUCHED_BODY: [f32; 2] = [1., 0.85];
/// Clear height the player needs above the feet to stand up.
pub const STANDING_ROOM: f32 = 1.9;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Crouch {
    crouched: bool,
    wait: f32,
    /// 0 standing, 1 fully down.
    amount: f32,
}

impl Crouch {
    /// Advances one frame. `room` tells whether [`STANDING_ROOM`] is clear; it
    /// is asked only when the player wants to stand up.
    pub fn step(&mut self, pressed: bool, grounded: bool, room: impl FnOnce() -> bool, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        self.wait = (self.wait - dt).max(0.);
        if pressed && self.wait <= 0. && grounded && (!self.crouched || room()) {
            self.crouched = !self.crouched;
            self.wait = TOGGLE_SECONDS;
        }
        let (target, remainder) = if self.crouched {
            (1., DOWN_REMAINDER)
        } else {
            (0., UP_REMAINDER)
        };
        self.amount = target + (self.amount - target) * remainder.powf(dt * 10.);
    }

    /// Puts the player down without a button, as a scripted scene does.
    pub fn lower(&mut self) {
        self.crouched = true;
    }

    pub fn crouched(&self) -> bool {
        self.crouched
    }

    /// 0 standing, 1 fully down; the body shape shrinks with it.
    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// Distance the eye is below its standing height.
    pub fn view_drop(&self) -> f32 {
        VIEW_DROP * self.amount
    }
}
