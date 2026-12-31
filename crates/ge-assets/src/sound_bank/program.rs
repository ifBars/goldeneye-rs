//! A sound's program: how loud, where, and which of its layers play. Values stay
//! in their source units; choosing and mixing belong to the host.
use super::{SOUND_STRIDE, Sound, WAVE_STRIDE, Wave};
use crate::binary::Bytes;
use anyhow::{Context, Result, ensure};

const POSITIONED: u32 = 0x0100_0000;
/// Layer flag: its reference is another sound of this bank, not a wave.
const NESTED: u8 = 0x02;
/// Resource class of a sound streamed from its own file.
const STREAM_CLASS: u32 = 0x2d40_0000;
const CROSSFADED: u8 = 0x10;

#[derive(Debug, Clone)]
pub struct Program<'a> {
    pub flags_raw: u32,
    /// Bends the distance falloff, in hundredths. Zero is linear.
    pub falloff_shape: i8,
    /// Percent, squared before use.
    pub volume: u8,
    pub pick_mode: u8,
    /// Percent of requests that sound at all.
    pub chance: u8,
    pub layers: Vec<Layer<'a>>,
}

impl Program<'_> {
    /// Whether distance matters. Other sounds are equally loud everywhere.
    pub fn positioned(&self) -> bool {
        self.flags_raw & POSITIONED != 0
    }
}

#[derive(Debug, Clone)]
pub struct Layer<'a> {
    /// Shortest and longest start delay, in units of ten milliseconds.
    pub delay: [i16; 2],
    /// Where in 0 to 100 a crossfaded layer fades in, is full and fades out.
    pub band: Option<[u8; 4]>,
    pub weight: u8,
    /// Fifths of a semitone, and a random part in tenths.
    pub pitch: i8,
    pub pitch_random: u8,
    /// Per channel: volume percent and its random part.
    pub channel_volumes: Vec<[u8; 2]>,
    pub source: LayerSource<'a>,
}

#[derive(Debug, Clone, Copy)]
pub enum LayerSource<'a> {
    Wave(Wave<'a>),
    Sound(Sound<'a>),
    /// A stream, by resource hash.
    Stream(u32),
}

impl<'a> Sound<'a> {
    pub fn program(self) -> Result<Program<'a>> {
        let data = self.bank.data;
        let at = self.bank.sound_start + self.index() * SOUND_STRIDE;
        let record = data.relative(at + 4)?;
        data.range(record, 0x21)?;
        let layers = usize::from(self.layer_count());
        let pairs = if layers == 0 {
            0
        } else {
            data.relative(at + 8)?
        };
        Ok(Program {
            flags_raw: data.u32(record)?,
            falloff_shape: data.u8(record + 0x1a)? as i8,
            volume: data.u8(record + 0x1d)?,
            pick_mode: data.u8(record + 0x1e)? >> 3,
            chance: data.u8(record + 0x20)?,
            layers: (0..layers)
                .map(|index| self.layer(data, pairs + index * 8))
                .collect::<Result<_>>()?,
        })
    }

    fn layer(self, data: Bytes<'a>, pair: usize) -> Result<Layer<'a>> {
        let at = data.relative(pair)?;
        let flags = data.u8(at + 0xb)?;
        let channels = usize::from(data.u8(at + 0xe)?);
        ensure!(channels <= 8, "sound layer channel count exceeds eight");
        let source = if flags & NESTED != 0 {
            LayerSource::Sound(self.nested(data, pair + 4)?)
        } else {
            let target = data.relative(pair + 4)?;
            let hash = data.u32(target)?;
            // A stream's record is in a table of its own, whose rows differ in
            // size, so only the hash tells the two apart.
            if hash & 0xfff0_0000 == STREAM_CLASS {
                LayerSource::Stream(hash)
            } else {
                let row = row(target, self.bank.wave_start, WAVE_STRIDE)
                    .context("resident wave reference is not a directory row")?;
                LayerSource::Wave(self.bank.wave(row)?)
            }
        };
        Ok(Layer {
            delay: [data.u16(at + 2)? as i16, data.u16(at + 4)? as i16],
            band: (flags & CROSSFADED != 0)
                .then(|| data.range(at + 6, 4)?.try_into().context("layer band"))
                .transpose()?,
            weight: data.u8(at + 0xa)?,
            pitch: data.u8(at + 0xc)? as i8,
            pitch_random: data.u8(at + 0xd)?,
            channel_volumes: (0..channels)
                .map(|channel| {
                    let at = at + 0x10 + channel * 4;
                    Ok([data.u8(at)?, data.u8(at + 1)?])
                })
                .collect::<Result<_>>()?,
            source,
        })
    }

    /// Whether the reference is a pointer to the sound's row or its hash is not
    /// established, so both are accepted. Only one of them can match.
    fn nested(self, data: Bytes<'a>, field: usize) -> Result<Sound<'a>> {
        let pointed = data
            .relative(field)
            .ok()
            .and_then(|at| row(at, self.bank.sound_start, SOUND_STRIDE))
            .and_then(|index| self.bank.sound(index).ok());
        match pointed {
            Some(sound) => Ok(sound),
            None => self
                .bank
                .find_sound(data.u32(field)?)?
                .context("nested sound is not in this bank"),
        }
    }
}

fn row(at: usize, start: usize, stride: usize) -> Option<usize> {
    let offset = at.checked_sub(start)?;
    offset.is_multiple_of(stride).then_some(offset / stride)
}
