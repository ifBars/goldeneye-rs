//! Authored inputs that make a hidden split-screen run play a match by itself:
//! the second player starts where the first one stands, walks ahead of it and
//! is shot. Everything after the inputs is the ordinary match.
use super::split::{MAX_PLAYERS, PlayerPose};
use ge_core::input::{Buttons, ControlDevice};

/// How far ahead the target walks, in metres.
const DISTANCE: f32 = 2.5;
/// Frames between two trigger pulls.
const TRIGGER_PERIOD: u32 = 16;

#[derive(Debug, Default)]
pub(super) struct Duel {
    frame: u32,
}

impl Duel {
    /// Movement sticks for this frame.
    pub fn sticks(poses: [Option<PlayerPose>; MAX_PLAYERS]) -> [[f32; 2]; MAX_PLAYERS] {
        let close = match poses {
            [Some(first), Some(second)] => {
                let [x, z] = [0, 2].map(|axis| second.position[axis] - first.position[axis]);
                x.hypot(z) < DISTANCE
            }
            _ => false,
        };
        [[0.; 2], [0., if close { 1. } else { 0. }]]
    }

    /// Advances one frame; only the first player shoots.
    pub fn trigger(&mut self) -> [Option<(ControlDevice, Buttons)>; MAX_PLAYERS] {
        self.frame = self.frame.wrapping_add(1);
        let pulled = self.frame % TRIGGER_PERIOD < TRIGGER_PERIOD / 2;
        let buttons = if pulled {
            Buttons::B
        } else {
            Buttons::default()
        };
        [Some((ControlDevice::Remote, buttons)), None]
    }
}

#[cfg(test)]
#[path = "tests/duel.rs"]
mod tests;
