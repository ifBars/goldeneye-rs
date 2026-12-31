//! In-game sound playback. Events from the mission become voices on the
//! existing audio output, once each, for the players sharing its speakers.
//!
//! Every failure here is silence: a sound that is unknown, still decoding or
//! unreadable is counted and skipped. Under `--mute` this owner is never made,
//! so nothing is decoded and no device is opened.
mod choices;
mod library;
mod stand_in;

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::Arc,
};

use ge_core::sound::{Cue, Heard, Listener, Range, SoundEvent, hear};
use serde::Serialize;

use crate::frontend_audio::FrontendAudio;
use library::{Library, Reply};

/// Decoded samples kept in memory across all sounds.
const CACHE_SAMPLES: usize = 32 * 1024 * 1024;

/// One playable sound.
#[derive(Clone)]
struct Clip {
    samples: Arc<[i16]>,
    rate: u32,
    channels: u16,
    /// `None` plays at full level wherever it happens.
    range: Option<Range>,
}

enum Slot {
    Loading,
    Ready(Clip),
    Missing,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Evidence {
    pub events: u64,
    pub started: u64,
    pub out_of_hearing: u64,
    pub still_loading: u64,
    /// Events with neither a source sound nor a stand-in.
    pub silent: u64,
    /// Voices from authored stand-ins instead of the supplied image.
    pub stand_ins: u64,
    pub no_free_voice: u64,
    pub decoded_sounds: usize,
    pub missing_sounds: Vec<String>,
    pub scope: &'static str,
}

const SCOPE: &str = "In-game cues on the host mixer. Distance falloff, the shared-speaker listener rule and footstep timing are host stand-ins, and cues without an identified source sound use authored stand-in noises. Not original mixing or timing.";

pub struct GameAudio {
    library: Library,
    sounds: BTreeMap<u32, Slot>,
    /// Decoded sounds in arrival order, for the cache budget.
    arrivals: VecDeque<u32>,
    cached_samples: usize,
    stand_ins: BTreeMap<stand_in::Kind, Clip>,
    evidence: Evidence,
}

impl GameAudio {
    pub fn new(disc: PathBuf) -> Self {
        Self {
            library: Library::new(disc),
            sounds: BTreeMap::new(),
            arrivals: VecDeque::new(),
            cached_samples: 0,
            stand_ins: BTreeMap::new(),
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
        self.sounds
            .retain(|_, slot| matches!(slot, Slot::Ready(_)));
        for &sound in choices::PRELOAD {
            self.request(sound);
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
            let Some((sound, clip)) = self.choose(event.cue) else {
                continue;
            };
            let heard = match clip.range {
                Some(range) => hear(ears, event.player, event.at, range),
                None => Some(Heard::CENTRE),
            };
            let Some(heard) = heard else {
                self.evidence.out_of_hearing += 1;
                continue;
            };
            if output.play_placed(
                clip.rate,
                clip.channels,
                clip.samples,
                heard.gains(),
                sound,
            ) {
                self.evidence.started += 1;
                self.evidence.stand_ins += u64::from(sound == 0);
            } else {
                self.evidence.no_free_voice += 1;
            }
        }
    }

    /// The source sound when it is ready, else the cue's stand-in. The word is
    /// zero for a stand-in.
    fn choose(&mut self, cue: Cue) -> Option<(u32, Clip)> {
        let mut loading = false;
        if let Some(sound) = choices::source_sound(cue) {
            match self.request(sound) {
                Slot::Ready(clip) => return Some((sound, clip.clone())),
                Slot::Loading => loading = true,
                Slot::Missing => {}
            }
        }
        if let Some(kind) = stand_in::Kind::of(cue) {
            let clip = self
                .stand_ins
                .entry(kind)
                .or_insert_with(|| kind.clip());
            return Some((0, clip.clone()));
        }
        if loading {
            self.evidence.still_loading += 1;
        } else {
            self.evidence.silent += 1;
        }
        None
    }

    fn request(&mut self, sound: u32) -> &Slot {
        let library = &mut self.library;
        self.sounds.entry(sound).or_insert_with(|| {
            if library.request(sound) {
                Slot::Loading
            } else {
                Slot::Missing
            }
        })
    }

    fn receive(&mut self) {
        while let Some(Reply { sound, clip }) = self.library.poll() {
            let slot = match clip {
                Ok(clip) => {
                    self.cached_samples += clip.samples.len();
                    self.arrivals.push_back(sound);
                    Slot::Ready(clip)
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
            if let Some(Slot::Ready(clip)) = self
                .arrivals
                .pop_front()
                .and_then(|oldest| self.sounds.remove(&oldest))
            {
                self.cached_samples -= clip.samples.len();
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

#[cfg(test)]
mod tests;
