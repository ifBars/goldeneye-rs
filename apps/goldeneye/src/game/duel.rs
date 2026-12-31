//! Authored inputs that make a hidden split-screen run play a match by itself:
//! the second player starts where the first one stands, walks ahead of it and
//! is shot. Everything after the inputs is the ordinary match.
use super::split::{MAX_PLAYERS, PlayerPose};
use crate::gameplay_input::{
    bindings::ClassicButton,
    devices::ChannelInput,
    local_players::LocalInput,
    player::{PlayerInput, Source},
};
use ge_core::input::{
    Buttons, ClassicStatus, ControlDevice, DeviceType, RemoteExtension, RemoteStatus,
};

/// How far ahead the target walks, in metres.
const DISTANCE: f32 = 2.5;
/// The same with a gamepad: inside the aim assist's range.
const PAD_DISTANCE: f32 = 8.;
/// Frames the gamepad player steps to one side before the other.
const SIDESTEP_PERIOD: u32 = 60;
/// Frames between two trigger pulls.
const TRIGGER_PERIOD: u32 = 16;

/// Who plays the first player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DuelProbe {
    /// A pointer that rests in the centre, standing still.
    Pointer,
    /// A gamepad that aims down the sights and sidesteps.
    Pad { assist: bool },
}

#[derive(Debug, Default)]
pub(super) struct Duel {
    frame: u32,
}

impl Duel {
    /// Movement sticks for this frame.
    pub fn sticks(
        probe: DuelProbe,
        poses: [Option<PlayerPose>; MAX_PLAYERS],
    ) -> [[f32; 2]; MAX_PLAYERS] {
        let distance = match probe {
            DuelProbe::Pointer => DISTANCE,
            DuelProbe::Pad { .. } => PAD_DISTANCE,
        };
        let close = match poses {
            [Some(first), Some(second)] => {
                let [x, z] = [0, 2].map(|axis| second.position[axis] - first.position[axis]);
                x.hypot(z) < distance
            }
            _ => false,
        };
        [[0.; 2], [0., if close { 1. } else { 0. }]]
    }

    /// Advances one frame; only the first player shoots.
    pub fn trigger(&mut self) -> [Option<(ControlDevice, Buttons)>; MAX_PLAYERS] {
        self.frame = self.frame.wrapping_add(1);
        let buttons = if self.pulled() {
            Buttons::B
        } else {
            Buttons::default()
        };
        [Some((ControlDevice::Remote, buttons)), None]
    }

    fn pulled(&self) -> bool {
        self.frame % TRIGGER_PERIOD < TRIGGER_PERIOD / 2
    }

    /// The first player's gamepad for this frame. It never touches the look
    /// stick, so only aim assist turns the view.
    pub fn pad(&mut self, assist: bool) -> LocalInput {
        self.frame = self.frame.wrapping_add(1);
        let mut hold = ClassicButton::Zl.kpad_bit();
        if self.pulled() {
            hold |= ClassicButton::Zr.kpad_bit();
        }
        let side = if (self.frame / SIDESTEP_PERIOD).is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        let mut sample = RemoteStatus::from_hold(0, 0, DeviceType::Classic);
        sample.extension = RemoteExtension::Classic(ClassicStatus {
            hold,
            trigger: 0,
            release: 0,
            left_stick: [side, 0.],
            right_stick: [0.; 2],
        });
        let mut aim = crate::gameplay_input::aim::AimInput::default();
        aim.stick.assist = assist;
        LocalInput {
            input: PlayerInput {
                source: Source::Pad(0),
                instance: None,
                device: ControlDevice::Classic,
                sample: ChannelInput::Remote(sample),
            },
            aim,
        }
    }
}

#[cfg(test)]
#[path = "tests/duel.rs"]
mod tests;
