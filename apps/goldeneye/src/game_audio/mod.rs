//! In-game sound playback. Events from the mission become voices on the
//! existing audio output, once each, for the players sharing its speakers.
//!
//! Every failure here is silence: a sound that is unknown, still decoding or
//! unreadable is counted and skipped. Under `--mute` there is no output:
//! sounds load and are counted for the report, and nothing can be heard.
mod choices;
mod library;
mod program;
mod stand_in;
mod streams;

use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    time::Instant,
};

use ge_core::sound::{Cue, Heard, Listener, Random, SoundEvent, hear};
use serde::Serialize;

use crate::frontend_audio::FrontendAudio;
use choices::Choices;
use library::{Library, Reply};
use program::{Content, Program};
use streams::{StreamReport, Streams};

/// Decoded samples kept in memory across all sounds.
const CACHE_SAMPLES: usize = 32 * 1024 * 1024;

/// How long a track fades when another takes over. The source's own time is not
/// known for the background track.
const TRACK_FADE: f32 = 1.;
/// Names no sound in the source's tables.
const NO_SOUND: u32 = 0x2d30_0000;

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
    /// How each kind of event was answered.
    pub cues: BTreeMap<String, CueCount>,
    /// When the first stand-ins answered, in seconds since the level began.
    pub stand_in_times: Vec<String>,
    /// Every sound asked for, by resource.
    pub sounds: BTreeMap<String, SoundReport>,
    /// Long sounds read while they play, by stream.
    pub streams: BTreeMap<String, StreamReport>,
    /// When each background track was asked for, in seconds since the level
    /// began.
    pub music: Vec<String>,
    pub scope: &'static str,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct CueCount {
    pub events: u64,
    /// Events answered with at least one sound of the supplied image.
    pub source: u64,
    pub stand_in: u64,
    pub silent: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SoundReport {
    pub loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Layers left out because they could not be decoded, and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped_layers: Vec<String>,
    /// Events that called for it, ready or not.
    pub triggered: u64,
    /// Voices started at no volume at all. More than a few point to a misread
    /// volume.
    #[serde(skip_serializing_if = "no_voices")]
    pub inaudible: u64,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde passes the field by reference."
)]
fn no_voices(count: &u64) -> bool {
    *count == 0
}

const STAND_IN_TIMES: usize = 32;

const SCOPE: &str = "In-game cues on the host mixer. Layer choice, volumes, pitch, ranges and the nearest-listener rule follow the source. The falloff bend is a fit, footstep timing, stereo placement and random numbers are host stand-ins, and cues without a ready source sound use authored noises. Without an output, started counts the voices that would have played.";

pub struct GameAudio {
    library: Library,
    choices: Choices,
    sounds: BTreeMap<u32, Slot>,
    /// Decoded sounds in arrival order, for the cache budget.
    arrivals: VecDeque<u32>,
    cached_samples: usize,
    stand_ins: BTreeMap<stand_in::Kind, Program>,
    /// Guns whose sounds are wanted before anyone fires.
    guns: Vec<u32>,
    level_began: Instant,
    random: Random,
    reports: BTreeMap<u32, SoundReport>,
    evidence: Evidence,
    streams: Streams,
    track: Track,
}

/// The mission's background track.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Track {
    None,
    /// Its program is still loading.
    Waiting(u32),
    Settled(u32),
}

impl GameAudio {
    pub fn new(disc: PathBuf) -> Self {
        Self {
            streams: Streams::new(disc.clone()),
            track: Track::None,
            library: Library::new(disc),
            choices: Choices::default(),
            sounds: BTreeMap::new(),
            arrivals: VecDeque::new(),
            cached_samples: 0,
            stand_ins: BTreeMap::new(),
            guns: vec![0],
            level_began: Instant::now(),
            random: Random::default(),
            reports: BTreeMap::new(),
            evidence: Evidence {
                scope: SCOPE,
                ..Evidence::default()
            },
        }
    }

    /// The guns players start with, by inventory key.
    pub fn expect_guns(&mut self, keys: impl IntoIterator<Item = u32>) {
        self.guns.extend(keys);
    }

    /// Starts loading while the level does, so its first sounds are ready.
    pub fn prepare(&mut self) {
        for gun in self.guns.clone() {
            self.preload(gun);
        }
    }

    /// A level named its banks: search those, and prepare the cues that are
    /// known before any of them happens.
    pub fn enter_level(&mut self, banks: Vec<u32>) {
        self.library.use_banks(banks);
        // A sound absent from the last level's banks may be in this one's.
        self.sounds.retain(|_, slot| !matches!(slot, Slot::Missing));
        self.level_began = Instant::now();
        self.leave_level();
        self.prepare();
    }

    /// Ends the music and every other long sound. The output drops what it still
    /// holds of them itself.
    pub fn leave_level(&mut self) {
        self.streams.forget();
        self.track = Track::None;
    }

    /// Takes finished sounds and keeps long ones going. Call every frame. True
    /// when the output was given something to play.
    pub fn update(&mut self, mut output: Output) -> bool {
        self.receive();
        if let Track::Waiting(sound) = self.track {
            match request(&mut self.sounds, &mut self.library, sound) {
                Slot::Ready(program) => {
                    self.track = Track::Settled(sound);
                    for voice in program.play([1.; 2], 0., &mut self.random) {
                        if let Content::Stream(stream) = voice.content {
                            self.streams.start(stream, sound, true, voice.gains);
                        }
                    }
                }
                Slot::Loading => {}
                Slot::Missing => self.track = Track::Settled(sound),
            }
        }
        self.streams.pump(output.as_deref_mut())
    }

    fn change_track(&mut self, sound: u32, output: Output) {
        if matches!(self.track, Track::Waiting(now) | Track::Settled(now) if now == sound) {
            return;
        }
        self.streams.stop(|_, music| music, TRACK_FADE, output);
        self.track = if matches!(sound, 0 | NO_SOUND) {
            Track::None
        } else {
            self.reports.entry(sound).or_default().triggered += 1;
            Track::Waiting(sound)
        };
        if self.evidence.music.len() < STAND_IN_TIMES {
            let seconds = self.level_began.elapsed().as_secs_f32();
            self.evidence
                .music
                .push(format!("{seconds:.2} {sound:#010x}"));
        }
    }

    fn preload(&mut self, weapon: u32) {
        for sound in self.choices.preload(weapon) {
            request(&mut self.sounds, &mut self.library, sound);
        }
    }

    pub fn play(&mut self, events: &[SoundEvent], ears: &[Listener], mut output: Output) {
        self.receive();
        for event in events {
            self.evidence.events += 1;
            if let Cue::StopResource { sound } = event.cue {
                if let Some(output) = &mut output {
                    output.stop_placed(Some(sound));
                }
                self.streams
                    .stop(|live, _| live == sound, 0., output.as_deref_mut());
                continue;
            }
            if let Cue::Music { sound } = event.cue {
                self.change_track(sound, output.as_deref_mut());
                continue;
            }
            if let Cue::WeaponSwitch { weapon } | Cue::Pickup { item: weapon } = event.cue {
                self.preload(weapon);
            }
            self.sound(event, ears, &mut output);
        }
    }

    /// Starts every source sound of the cue that is ready, or its stand-in when
    /// none is.
    fn sound(&mut self, event: &SoundEvent, ears: &[Listener], output: &mut Output) {
        let count = |evidence: &mut Evidence, add: fn(&mut CueCount)| {
            let cue = evidence.cues.entry(name(event.cue)).or_default();
            add(cue);
        };
        count(&mut self.evidence, |cue| cue.events += 1);
        let mut stage = Stage {
            event,
            ears,
            output,
            random: &mut self.random,
            evidence: &mut self.evidence,
            streams: &mut self.streams,
        };
        let mut ready = false;
        let mut loading = false;
        for (delay, sound) in self.choices.timed(event.cue) {
            let report = self.reports.entry(sound).or_default();
            report.triggered += 1;
            match request(&mut self.sounds, &mut self.library, sound) {
                Slot::Ready(program) => {
                    report.inaudible += stage.start(sound, program, delay);
                    ready = true;
                }
                Slot::Loading => loading = true,
                Slot::Missing => {}
            }
        }
        if ready {
            count(&mut self.evidence, |cue| cue.source += 1);
            return;
        }
        if let Some(kind) = stand_in::Kind::of(event.cue) {
            let program = self.stand_ins.entry(kind).or_insert_with(|| kind.program());
            stage.evidence.stand_ins += 1;
            stage.start(0, program, 0.);
            if self.evidence.stand_in_times.len() < STAND_IN_TIMES {
                let seconds = self.level_began.elapsed().as_secs_f32();
                let cue = name(event.cue);
                self.evidence
                    .stand_in_times
                    .push(format!("{seconds:.2} {cue}"));
            }
            count(&mut self.evidence, |cue| cue.stand_in += 1);
            return;
        }
        if loading {
            self.evidence.still_loading += 1;
        } else {
            self.evidence.silent += 1;
        }
        count(&mut self.evidence, |cue| cue.silent += 1);
    }

    /// Takes finished sounds. Call every frame, a level being loaded or not.
    pub fn receive(&mut self) {
        while let Some(reply) = self.library.poll() {
            self.accept(reply);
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

    fn accept(&mut self, reply: Reply) {
        let (sound, program) = match reply {
            Reply::Weapons(weapons) => {
                self.choices.weapons = weapons;
                self.prepare();
                return;
            }
            Reply::Sound {
                sound,
                epoch,
                program: Err(_),
            } if epoch != self.library.epoch => {
                // Another level's banks may hold it.
                self.sounds.remove(&sound);
                request(&mut self.sounds, &mut self.library, sound);
                return;
            }
            Reply::Sound { sound, program, .. } => (sound, program),
        };
        let report = self.reports.entry(sound).or_default();
        let slot = match program {
            Ok(program) => {
                report.loaded = true;
                report.error = None;
                report.skipped_layers.clone_from(&program.skipped);
                self.cached_samples += program.samples();
                self.arrivals.push_back(sound);
                Slot::Ready(program)
            }
            Err(error) => {
                eprintln!("in-game sound {sound:#010x} unavailable: {error:#}");
                report.error = Some(format!("{error:#}"));
                Slot::Missing
            }
        };
        self.sounds.insert(sound, slot);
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
            sounds: self
                .reports
                .iter()
                .map(|(sound, report)| (format!("{sound:#010x}"), report.clone()))
                .collect(),
            streams: self
                .streams
                .reports
                .iter()
                .map(|(stream, report)| (format!("{stream:#010x}"), report.clone()))
                .collect(),
            ..self.evidence.clone()
        }
    }
}

/// `None` when muted or the device is gone: the work is done and counted, and
/// nothing is played.
type Output<'a> = Option<&'a mut FrontendAudio>;

/// The cue for the report, with the resource it names.
fn name(cue: Cue) -> String {
    let (kind, key) = match cue {
        Cue::Shot { weapon } => ("Shot", weapon),
        Cue::DryFire { weapon } => ("DryFire", weapon),
        Cue::Reload { weapon } => ("Reload", weapon),
        Cue::WeaponSwitch { weapon } => ("WeaponSwitch", weapon),
        Cue::Pickup { item } => ("Pickup", item),
        Cue::PickupAmmunition { item } => ("PickupAmmunition", item),
        Cue::Resource { sound } => ("Resource", sound),
        other => return format!("{other:?}"),
    };
    format!("{kind} {key:#010x}")
}

/// Everything one event needs to start voices.
struct Stage<'a, 'o> {
    event: &'a SoundEvent,
    ears: &'a [Listener],
    output: &'a mut Output<'o>,
    random: &'a mut Random,
    evidence: &'a mut Evidence,
    streams: &'a mut Streams,
}

impl Stage<'_, '_> {
    /// Returns how many of the voices have no volume at all.
    fn start(&mut self, sound: u32, program: &mut Program, delay: f32) -> u64 {
        let heard = match (program.range, self.event.at) {
            (Some(range), Some(at)) => hear(self.ears, at, range),
            _ => Some(Heard::CENTRE),
        };
        let Some(heard) = heard else {
            self.evidence.out_of_hearing += 1;
            return 0;
        };
        let distance = (1. - heard.level) * 100.;
        let mut inaudible = 0;
        for voice in program.play(heard.gains(), distance, self.random) {
            inaudible += u64::from(voice.gains == [0.; 2]);
            let started = match voice.content {
                Content::Stream(stream) => {
                    self.streams.start(stream, sound, false, voice.gains);
                    true
                }
                Content::Pcm(pcm) => self.output.as_mut().is_none_or(|output| {
                    output.play_placed(sound, pcm, voice.gains, delay + voice.delay)
                }),
            };
            if started {
                self.evidence.started += 1;
            } else {
                self.evidence.no_free_voice += 1;
            }
        }
        inaudible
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
