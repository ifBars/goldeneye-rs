//! Guns lying in the live mission, and both players picking them up.
//!
//! The rules are `ge_core::combat`'s. The words on the screen are authored.
use ge_core::{
    combat::{Ground, Reach, Taken},
    input::{Buttons, ControlDevice},
};
use serde::Serialize;

use super::{
    live_weapon::LiveWeapon,
    split::{MAX_PLAYERS, PlayerPose},
};

/// Dropped guns one view can draw; the ground holds no more than this.
pub(crate) const MAX_SHOWN: usize = ge_render::figure::MAX_GUNS;
/// Seconds a finished pickup stays on the HUD. Authored.
const NOTE_SECONDS: f32 = 1.5;

/// What a player's half says about a pickup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Note {
    /// The button that would swap.
    Swap(&'static str),
    Ammunition,
    Swapped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub(crate) struct Evidence {
    pub dropped: u64,
    pub lying: usize,
    pub ammunition: [u64; MAX_PLAYERS],
    pub swaps: [u64; MAX_PLAYERS],
}

#[derive(Default)]
struct Hand {
    /// Buttons down in the last frame that ran, as in [`LiveWeapon`].
    previous: Option<Buttons>,
    note: Option<(Note, f32)>,
}

#[derive(Default)]
pub(super) struct Pickups {
    ground: Ground,
    hands: [Hand; MAX_PLAYERS],
    evidence: Evidence,
}

impl Pickups {
    /// A killed player's gun falls where they stood.
    pub fn died(&mut self, slot: usize, weapon: &mut LiveWeapon, position: [f32; 3]) {
        let before = weapon.armed();
        self.ground.drop_on_death(weapon.guns_mut(), position);
        self.evidence.dropped += u64::from(before);
        self.hands[slot].note = None;
    }

    /// A match ended: nothing carries over to the next one.
    pub fn clear(&mut self) {
        self.ground.clear();
        self.hands = Default::default();
    }

    /// One frame for a player. `pose` is `None` for a player who cannot act.
    pub fn step(
        &mut self,
        slot: usize,
        weapon: &mut LiveWeapon,
        pose: Option<PlayerPose>,
        held: Option<(ControlDevice, Buttons)>,
        dt: f32,
    ) -> Taken {
        let hand = &mut self.hands[slot];
        let use_pressed = use_pressed(held, hand.previous);
        hand.previous = held.map(|(_, buttons)| buttons);
        hand.note = hand
            .note
            .map(|(note, left)| (note, left - dt))
            .filter(|(note, left)| *left > 0. && !matches!(note, Note::Swap(_)));
        let Some(pose) = pose else {
            return Taken::Nothing;
        };
        let taken = self.ground.reach(
            weapon.guns_mut(),
            Reach {
                position: pose.position,
                use_pressed,
            },
        );
        match taken {
            Taken::Nothing | Taken::Added(_) => {}
            Taken::Prompt(_) => {
                let device = held.map_or(ControlDevice::Remote, |(device, _)| device);
                hand.note = Some((Note::Swap(use_label(device)), f32::INFINITY));
            }
            Taken::Ammunition(_) => {
                hand.note = Some((Note::Ammunition, NOTE_SECONDS));
                self.evidence.ammunition[slot] += 1;
            }
            Taken::Swapped(_) => {
                hand.note = Some((Note::Swapped, NOTE_SECONDS));
                self.evidence.swaps[slot] += 1;
            }
        }
        taken
    }

    pub fn note(&self, slot: usize) -> Option<Note> {
        self.hands[slot].note.map(|(note, _)| note)
    }

    /// Where guns lie, for drawing.
    pub fn shown(&self) -> [Option<[f32; 3]>; MAX_SHOWN] {
        let mut guns = self.ground.dropped().iter();
        std::array::from_fn(|_| guns.next().map(|gun| gun.position))
    }

    pub fn evidence(&self) -> Evidence {
        Evidence {
            lying: self.ground.dropped().len(),
            ..self.evidence
        }
    }
}

/// Use, action `0x4` of the original presets: the Remote's A, which is the E
/// key, the Classic's B, which is a generic pad's bottom face button, and the
/// GameCube's A while Z is up.
fn use_pressed(held: Option<(ControlDevice, Buttons)>, previous: Option<Buttons>) -> bool {
    let Some((device, held)) = held else {
        return false;
    };
    let button = match device {
        ControlDevice::Remote | ControlDevice::GameCube => Buttons::A,
        ControlDevice::Classic => Buttons::B,
    };
    let blocked = matches!(device, ControlDevice::GameCube) && held.contains(Buttons::ZR);
    !blocked && held.contains(button) && !previous.unwrap_or(held).contains(button)
}

fn use_label(device: ControlDevice) -> &'static str {
    match device {
        ControlDevice::Remote => "E",
        ControlDevice::Classic | ControlDevice::GameCube => "A",
    }
}

#[cfg(test)]
#[path = "tests/pickups.rs"]
mod tests;
