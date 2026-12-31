//! Decoded sounds with their layers, and what one play of them starts.
use ge_assets::{
    frontend_stream,
    sound_bank::{self, LayerSource},
};
use ge_core::sound::{Picker, Random, Range, band_level, pitch_ratio, volume_gain};

use anyhow::{Context, Result, bail, ensure};

use crate::frontend_audio::Pcm;

/// Hash class of a wave in the bank; streams from other files differ.
const RESIDENT_WAVE: u32 = 0x2da0_0000;
const LONGEST_SECONDS: u64 = 30;
/// Sounds may nest sounds; deeper than this is damage, not design.
const DEEPEST: usize = 4;
/// Pick mode seven crossfades its layers by distance.
const BY_DISTANCE: u8 = 7;

pub(super) struct Program {
    /// `None` is equally loud everywhere.
    pub range: Option<Range>,
    volume: u8,
    mode: u8,
    chance: u8,
    layers: Vec<Layer>,
    picker: Picker,
    /// Why each layer that could not be decoded was left out.
    pub skipped: Vec<String>,
}

struct Layer {
    /// Seconds, shortest and longest.
    delay: [f32; 2],
    band: Option<[u8; 4]>,
    weight: u8,
    /// Semitones, with a random part to either side.
    pitch: [f32; 2],
    channel_volumes: Vec<[u8; 2]>,
    source: Source,
}

enum Source {
    Wave(Pcm),
    Sound(Box<Program>),
    Stream(u32),
}

pub(super) enum Content {
    Pcm(Pcm),
    /// Read while it plays. Its pitch and delay are not applied.
    Stream(u32),
}

/// One voice to start.
pub(super) struct Voice {
    pub content: Content,
    pub gains: [f32; 2],
    pub delay: f32,
}

/// What a layer inherits from the sounds around it.
#[derive(Clone, Copy)]
struct Outer {
    gains: [f32; 2],
    delay: f32,
    semitones: f32,
}

impl Program {
    /// A plain sound: one wave at its own level.
    pub fn single(pcm: Pcm, range: Option<Range>) -> Self {
        Self {
            range,
            volume: 100,
            mode: 0,
            chance: 100,
            layers: vec![Layer {
                delay: [0.; 2],
                band: None,
                weight: 0,
                pitch: [0.; 2],
                channel_volumes: Vec::new(),
                source: Source::Wave(pcm),
            }],
            picker: Picker::default(),
            skipped: Vec::new(),
        }
    }

    /// Decodes a source sound. `ranges` are its runtime minimum and maximum. A
    /// layer that cannot be decoded is left out while any other can.
    pub fn decode(
        bank: sound_bank::View<'_>,
        sound: sound_bank::Sound<'_>,
        ranges: [f32; 2],
    ) -> Result<Self> {
        Self::decode_nested(bank, sound, ranges, 0)
    }

    fn decode_nested(
        bank: sound_bank::View<'_>,
        sound: sound_bank::Sound<'_>,
        [minimum, maximum]: [f32; 2],
        depth: usize,
    ) -> Result<Self> {
        ensure!(depth < DEEPEST, "sounds nest too deeply");
        let source = sound.program()?;
        let usable =
            minimum.is_finite() && maximum.is_finite() && minimum >= 0. && maximum > minimum;
        let range = (source.positioned() && usable).then(|| Range {
            minimum,
            maximum,
            shape: f32::from(source.falloff_shape) / 100.,
        });
        let mut layers = Vec::new();
        let mut skipped = Vec::new();
        for layer in &source.layers {
            let decoded = match layer.source {
                LayerSource::Wave(wave) => decode_wave(bank, wave, sound.hash()).map(Source::Wave),
                LayerSource::Stream(stream) => Ok(Source::Stream(stream)),
                LayerSource::Sound(nested) => {
                    Self::decode_nested(bank, nested, [minimum, maximum], depth + 1).map(
                        |mut program| {
                            skipped.append(&mut program.skipped);
                            Source::Sound(Box::new(program))
                        },
                    )
                }
            };
            match decoded {
                Ok(source) => layers.push(Layer {
                    delay: layer.delay.map(|value| f32::from(value.max(0)) / 100.),
                    band: layer.band,
                    weight: layer.weight,
                    pitch: [
                        f32::from(layer.pitch) / 5.,
                        f32::from(layer.pitch_random) / 10.,
                    ],
                    channel_volumes: match source {
                        Source::Wave(_) => layer.channel_volumes.clone(),
                        // Layers that name another sound store a volume of
                        // zero, yet are meant to be heard.
                        Source::Sound(_) => Vec::new(),
                        // Whether streams do too is not known.
                        Source::Stream(_) => {
                            let mut volumes = layer.channel_volumes.clone();
                            volumes.retain(|&volume| volume != [0; 2]);
                            volumes
                        }
                    },
                    source,
                }),
                Err(error) => skipped.push(format!("{error:#}")),
            }
        }
        if layers.is_empty() {
            bail!(
                "no layer can be played: {}",
                skipped.first().map_or("sound has none", String::as_str)
            );
        }
        Ok(Self {
            range,
            volume: source.volume,
            mode: source.pick_mode,
            chance: source.chance,
            layers,
            picker: Picker::default(),
            skipped,
        })
    }

    pub fn samples(&self) -> usize {
        self.layers
            .iter()
            .map(|layer| match &layer.source {
                Source::Wave(pcm) => pcm.samples.len(),
                Source::Sound(program) => program.samples(),
                Source::Stream(_) => 0,
            })
            .sum()
    }

    /// Chooses this play's layers. `distance` is how far into its range the
    /// sound is, 0 to 100. Empty when the sound's own chance skips it.
    pub fn play(&mut self, gains: [f32; 2], distance: f32, random: &mut Random) -> Vec<Voice> {
        let outer = Outer {
            gains,
            delay: 0.,
            semitones: 0.,
        };
        let mut voices = Vec::new();
        self.collect(outer, distance, random, &mut voices);
        voices
    }

    fn collect(&mut self, outer: Outer, distance: f32, random: &mut Random, out: &mut Vec<Voice>) {
        if random.unit() * 100. >= f32::from(self.chance) {
            return;
        }
        let weights: Vec<u8> = self.layers.iter().map(|layer| layer.weight).collect();
        let volume = volume_gain(f32::from(self.volume));
        for index in self.picker.pick(self.mode, &weights, random) {
            let layer = &mut self.layers[index];
            let band = match layer.band {
                Some(band) if self.mode == BY_DISTANCE => band_level(band, distance),
                _ => 1.,
            };
            if band <= 0. {
                continue;
            }
            let mut channel = |index: usize| match layer.channel_volumes.get(index) {
                Some(&[percent, spread]) => {
                    volume_gain(f32::from(percent) + random.either_side(f32::from(spread)))
                }
                None => 1.,
            };
            let left = channel(0);
            let right = if layer.channel_volumes.len() > 1 {
                channel(1)
            } else {
                left
            };
            let [shortest, longest] = layer.delay;
            let inner = Outer {
                gains: [
                    outer.gains[0] * volume * band * left,
                    outer.gains[1] * volume * band * right,
                ],
                delay: outer.delay + shortest + random.unit() * (longest - shortest).max(0.),
                semitones: outer.semitones + layer.pitch[0] + random.either_side(layer.pitch[1]),
            };
            match &mut layer.source {
                Source::Sound(program) => program.collect(inner, distance, random, out),
                Source::Stream(stream) => out.push(Voice {
                    content: Content::Stream(*stream),
                    gains: inner.gains,
                    delay: inner.delay,
                }),
                Source::Wave(pcm) => out.push(Voice {
                    content: Content::Pcm(Pcm {
                        rate: (pcm.rate as f32 * pitch_ratio(inner.semitones)) as u32,
                        ..pcm.clone()
                    }),
                    gains: inner.gains,
                    delay: inner.delay,
                }),
            }
        }
    }
}

fn decode_wave(bank: sound_bank::View<'_>, wave: sound_bank::Wave<'_>, sound: u32) -> Result<Pcm> {
    ensure!(
        wave.hash() & 0xfff0_0000 == RESIDENT_WAVE,
        "layer is a stream outside the bank"
    );
    let short = |frames: u64, rate: u32| {
        ensure!(
            frames <= u64::from(rate) * LONGEST_SECONDS,
            "sound is longer than an in-game effect"
        );
        Ok(())
    };
    if frontend_stream::is_pcm_wave(wave) {
        let plain = frontend_stream::read_pcm_wave(wave, bank)?;
        short(plain.frame_count as u64, plain.sample_rate)?;
        return Ok(Pcm {
            samples: plain.samples.into(),
            rate: plain.sample_rate,
            channels: plain.channels,
        });
    }
    let info = frontend_stream::read_resident_wave(wave, bank, sound)?;
    short(info.sample_frames, info.sample_rate)?;
    let mut read = |at: u64, count: usize| -> Result<Vec<u8>> {
        let at = usize::try_from(at)?;
        Ok(bank
            .bytes()
            .get(at..at + count)
            .context("wave read outside its bank")?
            .to_vec())
    };
    let mut samples = Vec::new();
    let mut decoder = info.decoder();
    while decoder.remaining_blocks(&info) > 0 {
        let count = decoder.remaining_blocks(&info).min(1024) as usize;
        samples.extend(decoder.decode_blocks(&info, count, &mut read)?.samples);
    }
    Ok(Pcm {
        samples: samples.into(),
        rate: info.sample_rate,
        channels: info.channels,
    })
}
