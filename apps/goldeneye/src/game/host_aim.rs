//! The aim point the centred and free styles keep between frames, and how it
//! turns the player. The original style does not use it.
use crate::gameplay_input::aim::AimInput;
use ge_core::input::{LOOK_GAIN, free_aim};
use std::f32::consts::FRAC_PI_4;

#[derive(Default)]
pub(super) struct HostAim {
    /// Radians from the view centre, x right and y up.
    pub offset: [f32; 2],
    /// The mouse total the last frame consumed.
    motion: Option<[f64; 2]>,
}

/// The input one frame of aim comes from.
#[derive(Debug, Clone, Copy)]
pub(super) enum Drive {
    /// A stick's look pair and the original turn rates.
    Stick { look: [f32; 2], rates: [f32; 2] },
    /// Radians the mouse moved.
    Mouse([f32; 2]),
}

impl HostAim {
    /// Mouse motion since the previous call. Call every frame, so motion made
    /// while the player cannot turn is not applied later.
    pub fn take_motion(&mut self, total: [f64; 2]) -> [f32; 2] {
        let last = self.motion.replace(total).unwrap_or(total);
        std::array::from_fn(|i| (total[i] - last[i]) as f32)
    }

    /// Returns the yaw velocity and the new pitch (player +0xc64, negative
    /// looking up). `None` when the style or the frame step has no turn.
    pub fn turn(
        &mut self,
        aim: AimInput,
        drive: Drive,
        pitch: f32,
        seconds: f32,
    ) -> Option<(f32, f32)> {
        let tuning = aim.style.tuning(matches!(drive, Drive::Stick { .. }))?;
        if seconds <= 0. {
            return None;
        }
        let delta = match drive {
            Drive::Stick { look, rates } => {
                std::array::from_fn(|i| look[i] * LOOK_GAIN * rates[i] * seconds)
            }
            Drive::Mouse(delta) => delta,
        };
        let room = [FRAC_PI_4 - pitch, pitch + FRAC_PI_4];
        let step = free_aim(self.offset, delta, tuning, room, seconds);
        self.offset = step.offset;
        Some((step.view[0] / seconds, pitch - step.view[1]))
    }
}

#[cfg(test)]
#[path = "tests/host_aim.rs"]
mod tests;
