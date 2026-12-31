//! In-game sound playback. Events from the mission become voices on the
//! existing audio output, once each, for the players sharing its speakers.
//!
//! Every failure here is silence: a sound that is unknown, still decoding or
//! unreadable is counted and skipped. Under `--mute` this owner is never made,
//! so nothing is decoded and no device is opened.
mod choices;
mod library;
mod program;
mod stand_in;

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
};

use ge_core::sound::{Cue, Heard, Listener, Random, SoundEvent, hear};
use serde::Serialize;

use crate::frontend_audio::FrontendAudio;
use choices::Choices;
use library::{Library, Reply};
use program::Program;

/// Decoded samples kept in memory across all sounds.
const CACHE_SAMPLES: usize = 32 * 1024 * 1024;

enum Slot {
    Loading,
    Ready(Program),
    Missing,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Evidence {
    pub events: u64,
    /// Voices, of which one event may start several.
    pub started: u64,
    pub out_of_hearing: u64,
    pub still_loading: u64,
    /// Events with neither a source sound nor a stand-in.
    pub silent: u64,
    /// Events that used an authored stand-in instead of the supplied image.
    pub stand_ins: u64,
    pub no_free_voice: u64,
    pub decoded_sounds: usize,
    pub missing_sounds: Vec<String>,
    pub scope: &'static str,
}

const SCOPE: &str = "In-game cues on the host mixer. Layer choice, volumes, pitch, ranges and the nearest-listener rule follow the source. The falloff bend is a fit, footstep timing, stereo placement and random numbers are host stand-ins, and cues without a ready source sound use authored noises.";

pub struct GameAudio {
    library: Library,
    choices: Choices,
    sounds: BTreeMap<u32, Slot>,
    /// Decoded sounds in arrival order, for the cache budget.
    arrivals: VecDeque<u32>,
    cached_samples: usize,
    stand_ins: BTreeMap<stand_in::Kind, Program>,
    random: Random,
    evidence: Evidence,
}

impl GameAudio {
    pub fn new(disc: PathBuf) -> Self {
        Self {
            library: Library::new(disc),
            choices: Choices::default(),
            sounds: BTreeMap::new(),
            arrivals: VecDeque::new(),
            cached_samples: 0,
            stand_ins: BTreeMap::new(),
            random: Random::default(),
            evidence: Evidence {
                scope: SCOPE,
                ..Evidence::default()
            },
        }
    }

    /// A level named its banks: search those, and prepare the cues that are
    /// known before any of them happens.
    pub fn enter_level(&mut self, banks: Vec<u32>) {
        self.library.use_banks(banks);
        // A sound absent from the last level's banks may be in this one's.
        self.sounds.retain(|_, slot| matches!(slot, Slot::Ready(_)));
        self.preload(0);
    }

    fn preload(&mut self, weapon: u32) {
        for sound in self.choices.preload(weapon) {
            request(&mut self.sounds, &mut self.library, sound);
        }
    }

    pub fn play(&mut self, events: &[SoundEvent], ears: &[Listener], output: &mut FrontendAudio) {
        self.receive();
        for event in events {
            self.evidence.events += 1;
            if let Cue::StopResource { sound } = event.cue {
                output.stop_placed(Some(sound));
                continue;
            }
            if let Cue::WeaponSwitch { weapon } | Cue::Pickup { item: weapon } = event.cue {
                self.preload(weapon);
            }
            self.sound(event, ears, output);
        }
    }

    /// Starts every source sound of the cue that is ready, or its stand-in when
    /// none is.
    fn sound(&mut self, event: &SoundEvent, ears: &[Listener], output: &mut FrontendAudio) {
        let mut stage = Stage {
            event,
            ears,
            output,
            random: &mut self.random,
            evidence: &mut self.evidence,
        };
        let mut ready = false;
        let mut loading = false;
        for (delay, sound) in self.choices.timed(event.cue) {
            match request(&mut self.sounds, &mut self.library, sound) {
                Slot::Ready(program) => {
                    stage.start(sound, program, delay);
                    ready = true;
                }
                Slot::Loading => loading = true,
                Slot::Missing => {}
            }
        }
        if ready {
            return;
        }
        if let Some(kind) = stand_in::Kind::of(event.cue) {
            let program = self.stand_ins.entry(kind).or_insert_with(|| kind.program());
            stage.evidence.stand_ins += 1;
            stage.start(0, program, 0.);
        } else if loading {
            self.evidence.still_loading += 1;
        } else {
            self.evidence.silent += 1;
        }
    }

    fn receive(&mut self) {
        while let Some(reply) = self.library.poll() {
            let (sound, program) = match reply {
                Reply::Weapons(weapons) => {
                    self.choices.weapons = weapons;
                    self.preload(0);
                    continue;
                }
                Reply::Sound { sound, program } => (sound, program),
            };
            let slot = match program {
                Ok(program) => {
                    self.cached_samples += program.samples();
                    self.arrivals.push_back(sound);
                    Slot::Ready(program)
                }
                Err(error) => {
                    eprintln!("in-game sound {sound:#010x} unavailable: {error:#}");
                    Slot::Missing
                }
            };
            self.sounds.insert(sound, slot);
        }
        // The newest sound always stays, whatever its size.
        while self.cached_samples > CACHE_SAMPLES && self.arrivals.len() > 1 {
            if let Some(Slot::Ready(program)) = self
                .arrivals
                .pop_front()
                .and_then(|oldest| self.sounds.remove(&oldest))
            {
                self.cached_samples -= program.samples();
            }
        }
    }

    pub fn evidence(&self) -> Evidence {
        Evidence {
            decoded_sounds: self.arrivals.len(),
            missing_sounds: self
                .sounds
                .iter()
                .filter(|(_, slot)| matches!(slot, Slot::Missing))
                .map(|(sound, _)| format!("{sound:#010x}"))
                .collect(),
            ..self.evidence.clone()
        }
    }
}

/// Everything one event needs to start voices.
struct Stage<'a> {
    event: &'a SoundEvent,
    ears: &'a [Listener],
    output: &'a mut FrontendAudio,
    random: &'a mut Random,
    evidence: &'a mut Evidence,
}

impl Stage<'_> {
    fn start(&mut self, sound: u32, program: &mut Program, delay: f32) {
        let heard = match (program.range, self.event.at) {
            (Some(range), Some(at)) => hear(self.ears, at, range),
            _ => Some(Heard::CENTRE),
        };
        let Some(heard) = heard else {
            self.evidence.out_of_hearing += 1;
            return;
        };
        let distance = (1. - heard.level) * 100.;
        for voice in program.play(heard.gains(), distance, self.random) {
            let started =
                self.output
                    .play_placed(sound, voice.pcm, voice.gains, delay + voice.delay);
            if started {
                self.evidence.started += 1;
            } else {
                self.evidence.no_free_voice += 1;
            }
        }
    }
}

fn request<'a>(
    sounds: &'a mut BTreeMap<u32, Slot>,
    library: &mut Library,
    sound: u32,
) -> &'a mut Slot {
    sounds.entry(sound).or_insert_with(|| {
        if library.request(sound) {
            Slot::Loading
        } else {
            Slot::Missing
        }
    })
}

#[cfg(test)]
mod tests;
