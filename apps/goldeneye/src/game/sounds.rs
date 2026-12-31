//! Audible events of the live mission. The worker collects them and the window
//! takes them; nothing here can fail or delay a frame.
use ge_core::{
    camera::CameraView,
    movement::body::CONTACT_GROUND,
    sound::{Cue, Footsteps, Listener, MAX_FRAME_EVENTS, SoundEvent, SoundQueue},
};

use super::live_movement::Evidence;
use crate::mission::MissionContext;

/// The most local players one PC seats.
const PLAYERS: usize = 4;
/// Level row words naming its sound banks.
const BANK_WORDS: [usize; 3] = [0x50 / 4, 0x54 / 4, 0x58 / 4];

/// Worker side: gameplay pushes into `queue`.
#[derive(Default)]
pub(super) struct Sounds {
    pub queue: SoundQueue,
    feet: [Footsteps; PLAYERS],
}

impl Sounds {
    /// Footsteps from one player's committed movement.
    pub fn movement(&mut self, player: u8, moved: &Evidence) {
        let (Some(feet), Some(at)) = (self.feet.get_mut(usize::from(player)), moved.after) else {
            return;
        };
        let grounded = moved.last_contact_word & CONTACT_GROUND != 0;
        if let Some(left) = feet.frame(at, grounded, false) {
            self.queue
                .push(SoundEvent::by_player(Cue::Footstep { left }, player, at));
        }
    }
}

pub(super) fn level_banks(context: &MissionContext) -> Vec<u32> {
    context
        .registry()
        .selected_primary()
        .map_or_else(Vec::new, |row| {
            let words = row.words_raw();
            BANK_WORDS
                .into_iter()
                .map(|index| words[index])
                .filter(|&bank| !matches!(bank, 0 | u32::MAX))
                .collect()
        })
}

/// Window side.
#[derive(Default)]
pub(super) struct Pending {
    pub banks: Option<Vec<u32>>,
    pub events: Vec<SoundEvent>,
}

impl Pending {
    pub fn receive(&mut self, events: Vec<SoundEvent>) {
        let room = MAX_FRAME_EVENTS.saturating_sub(self.events.len());
        self.events.extend(events.into_iter().take(room));
    }
}

pub(super) fn listener(player: u8, view: &CameraView) -> Option<Listener> {
    let forward: [f32; 3] = std::array::from_fn(|axis| view.target[axis] - view.eye[axis]);
    let up = view.up;
    let right = [
        up[1] * forward[2] - up[2] * forward[1],
        up[2] * forward[0] - up[0] * forward[2],
        up[0] * forward[1] - up[1] * forward[0],
    ];
    let length = right.iter().map(|value| value * value).sum::<f32>().sqrt();
    (length.is_finite() && length > 0.).then(|| Listener {
        player,
        position: view.eye,
        right: right.map(|value| value / length),
    })
}

#[cfg(test)]
#[path = "tests/sounds.rs"]
mod tests;
