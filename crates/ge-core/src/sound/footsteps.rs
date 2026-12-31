/// Ground covered between two steps. The original takes footsteps from its
/// animations; this distance is a stand-in.
const STRIDE: f32 = 1.5;
/// A longer move in one frame is a spawn or teleport, not walking.
const LONGEST_MOVE: f32 = 1.;

/// Turns one player's movement into footsteps.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Footsteps {
    last: Option<[f32; 3]>,
    walked: f32,
    left: bool,
}

impl Footsteps {
    /// Returns whether it is the left foot on the frames a foot lands. Call once per frame with the
    /// player's position; crouched players pass `quiet` and make no sound.
    pub fn frame(&mut self, position: [f32; 3], grounded: bool, quiet: bool) -> Option<bool> {
        let last = self.last.replace(position)?;
        let moved = (position[0] - last[0]).hypot(position[2] - last[2]);
        if !grounded || quiet || !(0. ..=LONGEST_MOVE).contains(&moved) {
            self.walked = 0.;
            return None;
        }
        self.walked += moved;
        if self.walked < STRIDE {
            return None;
        }
        self.walked -= STRIDE;
        self.left = !self.left;
        Some(self.left)
    }
}
