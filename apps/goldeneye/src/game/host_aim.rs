//! How the mouse turns a player with centred aim. Nothing else uses it.
use std::f32::consts::FRAC_PI_4;

#[derive(Default)]
pub(super) struct HostAim {
    /// The mouse total the last frame consumed.
    motion: Option<[f64; 2]>,
}

impl HostAim {
    /// Mouse motion since the previous call. Call every frame, so motion made
    /// while the player cannot turn is not applied later.
    pub fn take_motion(&mut self, total: [f64; 2]) -> [f32; 2] {
        let last = self.motion.replace(total).unwrap_or(total);
        std::array::from_fn(|i| (total[i] - last[i]) as f32)
    }
}

/// Turns by `motion`, the radians the mouse moved, x right and y up. Returns
/// the yaw velocity and the new pitch (player +0xc64, negative looking up, held
/// to the original limit). `None` when the frame step has no turn.
pub(super) fn turn(motion: [f32; 2], pitch: f32, seconds: f32) -> Option<(f32, f32)> {
    (seconds > 0.).then(|| {
        (
            motion[0] / seconds,
            (pitch - motion[1]).clamp(-FRAC_PI_4, FRAC_PI_4),
        )
    })
}

#[cfg(test)]
#[path = "tests/host_aim.rs"]
mod tests;
