//! How the centred style turns the player. The original style does not use it.
use crate::gameplay_input::aim::{AimInput, AimStyle};
use ge_core::input::LOOK_GAIN;
use std::f32::consts::FRAC_PI_4;

#[derive(Default)]
pub(super) struct HostAim {
    /// The mouse total the last frame consumed.
    motion: Option<[f64; 2]>,
}

/// The input one frame of aim comes from.
#[derive(Debug, Clone, Copy)]
pub(super) enum Drive {
    /// A stick's look pair and the original turn rates.
    Stick { look: [f32; 2], rates: [f32; 2] },
    /// Radians the mouse moved, x right and y up.
    Mouse([f32; 2]),
}

impl HostAim {
    /// Mouse motion since the previous call. Call every frame, so motion made
    /// while the player cannot turn is not applied later.
    pub fn take_motion(&mut self, total: [f64; 2]) -> [f32; 2] {
        let last = self.motion.replace(total).unwrap_or(total);
        std::array::from_fn(|i| (total[i] - last[i]) as f32)
    }
}

/// Returns the yaw velocity and the new pitch (player +0xc64, negative looking
/// up, held to the original limit). `None` when the style or the frame step
/// has no turn.
pub(super) fn turn(aim: AimInput, drive: Drive, pitch: f32, seconds: f32) -> Option<(f32, f32)> {
    if aim.style == AimStyle::Original || seconds <= 0. {
        return None;
    }
    let delta: [f32; 2] = match drive {
        Drive::Stick { look, rates } => {
            std::array::from_fn(|i| look[i] * LOOK_GAIN * rates[i] * seconds)
        }
        Drive::Mouse(delta) => delta,
    };
    Some((
        delta[0] / seconds,
        (pitch - delta[1]).clamp(-FRAC_PI_4, FRAC_PI_4),
    ))
}

#[cfg(test)]
#[path = "tests/host_aim.rs"]
mod tests;
