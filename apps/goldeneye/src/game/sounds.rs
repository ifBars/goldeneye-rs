//! Audible events of the live mission. The worker collects them and the window
//! takes them; nothing here can fail or delay a frame.
use ge_core::{
    camera::CameraView,
    combat::{ShotEnd, StepEvents, Taken},
    sound::{Cue, Footsteps, Listener, MAX_FRAME_EVENTS, SoundEvent, SoundQueue},
    versus::{Event, VersusStatus},
};

use super::{live_fall::Landing, live_triggers::TriggerSound, split::MAX_PLAYERS};
use crate::mission::MissionContext;

/// The most local players one PC seats.
const PLAYERS: usize = 4;
/// Level row words naming its sound banks.
const BANK_WORDS: [usize; 3] = [0x50 / 4, 0x54 / 4, 0x58 / 4];

/// One player's movement in one frame.
#[derive(Default)]
pub(super) struct Feet {
    /// Where the player stands; `None` before they exist.
    pub at: Option<[f32; 3]>,
    pub grounded: bool,
    pub crouched: bool,
    pub landing: Option<Landing>,
}

/// Worker side: gameplay pushes into `queue`.
#[derive(Default)]
pub(super) struct Sounds {
    pub queue: SoundQueue,
    feet: [Footsteps; PLAYERS],
    held: [Option<u32>; MAX_PLAYERS],
    match_running: bool,
    clock_beat: Option<u32>,
}

impl Sounds {
    /// Footsteps and landings from one player's committed movement.
    pub fn movement(&mut self, player: u8, feet: Feet) {
        let (Some(steps), Some(at)) = (self.feet.get_mut(usize::from(player)), feet.at) else {
            return;
        };
        if let Some(Landing { hard }) = feet.landing {
            self.queue
                .push(SoundEvent::by_player(Cue::Land { hard }, player, at));
        }
        if let Some(left) = steps.frame(at, feet.grounded, feet.crouched) {
            self.queue
                .push(SoundEvent::by_player(Cue::Footstep { left }, player, at));
        }
    }

    /// One player's gun after its frame. `held` is its inventory key.
    pub fn weapon(&mut self, slot: usize, at: [f32; 3], held: Option<u32>, did: StepEvents) {
        let changed = std::mem::replace(&mut self.held[slot], held) != held;
        let Some(weapon) = held else {
            return;
        };
        for (happened, cue) in [
            (changed, Cue::WeaponSwitch { weapon }),
            (did.fired, Cue::Shot { weapon }),
            (did.dry, Cue::DryFire { weapon }),
            (did.reload_started, Cue::Reload { weapon }),
        ] {
            if happened {
                self.by_slot(cue, slot, at);
            }
        }
    }

    pub fn pickup(&mut self, slot: usize, at: [f32; 3], taken: Taken) {
        let cue = match taken {
            Taken::Nothing | Taken::Prompt(_) => return,
            Taken::Ammunition(gun) => Cue::PickupAmmunition {
                item: gun.inventory_key,
            },
            Taken::Added(gun) | Taken::Swapped(gun) => Cue::Pickup {
                item: gun.inventory_key,
            },
        };
        self.by_slot(cue, slot, at);
    }

    pub fn triggers(&mut self, started: Vec<TriggerSound>) {
        for TriggerSound { resource, at } in started {
            let cue = Cue::Resource { sound: resource };
            self.queue
                .push(at.map_or_else(|| SoundEvent::everywhere(cue), |at| SoundEvent::at(cue, at)));
        }
    }

    pub fn music(&mut self, track: Option<u32>) {
        if let Some(sound) = track {
            self.queue
                .push(SoundEvent::everywhere(Cue::Music { sound }));
        }
    }

    pub fn hud(&mut self, changes: Vec<ge_core::hud::notices::SoundEvent>) {
        use ge_core::hud::notices::SoundEvent as Change;
        for change in changes {
            self.queue.push(SoundEvent::everywhere(match change {
                Change::Start(sound) => Cue::Resource { sound },
                Change::Stop(sound) => Cue::StopResource { sound },
            }));
        }
    }

    pub fn impact(&mut self, end: &ShotEnd) {
        match end {
            ShotEnd::Player(hit) => self.by_slot(Cue::PlayerHit, hit.target, hit.point),
            ShotEnd::World { point, .. } => {
                self.queue.push(SoundEvent::at(Cue::WorldHit, *point));
            }
            ShotEnd::Miss => {}
        }
    }

    /// The match's events; `at` is where the players stood before any respawn.
    pub fn versus(&mut self, events: &[Event], at: [[f32; 3]; MAX_PLAYERS]) {
        let starting = !self.match_running;
        for event in events {
            match *event {
                Event::Spawned { .. } if starting => {
                    if !std::mem::replace(&mut self.match_running, true) {
                        self.queue.push(SoundEvent::everywhere(Cue::MatchStart));
                    }
                }
                Event::Spawned { slot, pose } => {
                    self.by_slot(Cue::Respawn, slot, pose.position);
                }
                Event::Died { slot, .. } => self.by_slot(Cue::PlayerDeath, slot, at[slot]),
                Event::Ended { .. } => {
                    self.match_running = false;
                    self.queue.push(SoundEvent::everywhere(Cue::MatchEnd));
                }
            }
        }
    }

    /// The last seconds of a timed match, as every player hears them.
    pub fn clock(&mut self, status: Option<VersusStatus>) {
        let beat = status
            .filter(|status| status.result.is_none())
            .and_then(|status| clock_beat(status.remaining_seconds?));
        if beat != self.clock_beat && beat.is_some() {
            self.queue.push(SoundEvent::everywhere(Cue::MatchClock));
        }
        self.clock_beat = beat;
    }

    fn by_slot(&mut self, cue: Cue, slot: usize, at: [f32; 3]) {
        if let Ok(player) = u8::try_from(slot) {
            self.queue.push(SoundEvent::by_player(cue, player, at));
        }
    }
}

/// Which beat of the flashing clock this is: once a second in the last twenty
/// seconds and twice a second in the last five.
fn clock_beat(remaining: f32) -> Option<u32> {
    const FLASHING: f32 = 20.;
    const FAST: f32 = 5.;
    (remaining > 0. && remaining <= FLASHING).then(|| {
        if remaining <= FAST {
            (remaining * 2.).ceil() as u32
        } else {
            (remaining + FAST).ceil() as u32
        }
    })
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
