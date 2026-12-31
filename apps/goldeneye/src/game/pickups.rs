//! Guns lying in the live mission, and both players picking them up.
//!
//! The rules are `ge_core::combat`'s. The words on the screen are authored.
use ge_core::{
    combat::{Ground, Reach, Taken},
    input::{Buttons, ControlDevice},
};
use serde::Serialize;

use super::{
    live_triggers::{Hands, Offer},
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
    /// The button that would work a button or a door in the level.
    Offer(&'static str, Offer),
    Ammunition,
    Swapped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub(crate) struct Evidence {
    pub dropped: u64,
    pub lying: usize,
    /// Placed guns granted without a button.
    pub added: [u64; MAX_PLAYERS],
    pub ammunition: [u64; MAX_PLAYERS],
    pub swaps: [u64; MAX_PLAYERS],
}

#[derive(Default)]
struct Hand {
    /// Buttons down in the last frame that ran, as in [`LiveWeapon`].
    previous: Option<Buttons>,
    note: Option<(Note, f32)>,
    /// Use went down in the last frame that ran.
    pressed: bool,
    /// What the level's triggers gave since then.
    placed: Taken,
    /// The button or door that has Use before any gun.
    offer: Option<Offer>,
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

    /// What a player brings to the guns placed in the level, which the triggers
    /// offer before [`Self::step`] runs. Report the outcome to [`Self::placed`].
    pub fn hands<'a>(&'a mut self, slot: usize, weapon: &'a mut LiveWeapon) -> Hands<'a> {
        Hands {
            guns: weapon.guns_mut(),
            ground: &mut self.ground,
            use_pressed: self.hands[slot].pressed,
            taken: Taken::Nothing,
            offer: None,
        }
    }

    pub fn placed(&mut self, slot: usize, taken: Taken, offer: Option<Offer>) {
        self.hands[slot].placed = taken;
        self.hands[slot].offer = offer;
    }

    /// A button or a door in the level has this player's Use.
    pub fn offers_use(&self, slot: usize) -> bool {
        self.hands[slot].offer.is_some()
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
        // The dead do not open doors with their last press.
        hand.pressed = use_pressed && pose.is_some();
        let placed = std::mem::take(&mut hand.placed);
        hand.note = hand
            .note
            .map(|(note, left)| (note, left - dt))
            .filter(|(note, left)| *left > 0. && !matches!(note, Note::Swap(_) | Note::Offer(..)));
        let Some(pose) = pose else {
            return Taken::Nothing;
        };
        let taken = if placed == Taken::Nothing {
            let reach = Reach {
                position: pose.position,
                use_pressed: use_pressed && hand.offer.is_none(),
            };
            self.ground.reach(weapon.guns_mut(), reach)
        } else {
            placed
        };
        let device = held.map_or(ControlDevice::Remote, |(device, _)| device);
        match taken {
            Taken::Nothing => {}
            Taken::Added(_) => self.evidence.added[slot] += 1,
            Taken::Prompt(_) => {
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
        if let Some(offer) = hand.offer {
            hand.note = Some((Note::Offer(use_label(device), offer), f32::INFINITY));
        }
        taken
    }

    pub fn note(&self, slot: usize) -> Option<Note> {
        self.hands[slot].note.map(|(note, _)| note)
    }

    /// Where guns lie, for drawing: the dropped ones, then as many of the
    /// level's own `placed` as fit.
    pub fn shown(&self, placed: &[[f32; 3]]) -> [Option<[f32; 3]>; MAX_SHOWN] {
        let dropped = self.ground.dropped().iter().map(|gun| gun.position);
        let mut guns = dropped.chain(placed.iter().copied());
        std::array::from_fn(|_| guns.next())
    }

    pub fn evidence(&self) -> Evidence {
        Evidence {
            lying: self.ground.dropped().len(),
            ..self.evidence
        }
    }
}

impl Pickups {
    /// Whether Use goes down in the frame [`Self::step`] sees next.
    pub fn pressing(&self, slot: usize, held: Option<(ControlDevice, Buttons)>) -> bool {
        use_pressed(held, self.hands[slot].previous)
    }

    /// Something else took this Use press: [`Self::step`] will not see it.
    pub fn spend(&mut self, slot: usize, held: Option<(ControlDevice, Buttons)>) {
        self.hands[slot].previous = held.map(|(_, buttons)| buttons);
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
