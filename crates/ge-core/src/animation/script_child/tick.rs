//! Class-four virtual +28 (`80325660`) on a playing script: the ordinary
//! (initflag0) script pass `803256c0` at the current phase, then the phase
//! advance `803269d0`. Only the event-free branch that keeps its selected play
//! command is reconstructed; every other reached branch is reported.
use super::{ClipPointer, Header, NodeId, Store, initialization::Entry, position, rate};
use crate::animation::{
    clock::{PhaseInputs, advance_phase},
    live::Unreconstructed,
};
use anyhow::{Context, Result, ensure};

/// Script state words that enable the event scan of `80325dc0`.
const EVENT_FLAGS: u32 = 0x0001_1cf8;
const PLAYING: u32 = 2;
const LOOPING: u32 = 1;
/// Animation body +0x38 bit that reaches `803229b0` while playing.
const ROOT_MOTION: u32 = 4;
const COMMAND_PLAY: u8 = 2;
const COMMAND_END: u8 = 0x12;

/// The resident script and clip bodies the pass reads.
pub trait Source: position::Source {
    /// Script +4.
    fn duration(&mut self) -> Result<u32>;
    /// Script +0x40.
    fn state_flags(&mut self) -> Result<u32>;
    fn entry(&mut self, offset: u32) -> Result<Entry>;
    /// Animation body +0x0e of a resident clip.
    fn animation_frames(&mut self, file: u32, binding: position::Binding) -> Result<u16>;
    /// Animation body +0x38 of a resident clip.
    fn consumer_flags(&mut self, file: u32, binding: position::Binding) -> Result<u32>;
}

#[derive(Debug, Clone, Copy)]
pub struct Inputs {
    pub rate: rate::Inputs,
    /// Animator +0x108.
    pub component_speed_bits: u32,
    /// The engine's animation step global.
    pub step_bits: u32,
    pub maximum_entries: usize,
}

#[allow(
    clippy::manual_clamp,
    reason = "Source comparisons replace negative zero with the positive-zero lower bound"
)]
fn unit(value: f32) -> f32 {
    if value >= 1.0 {
        1.0
    } else if value <= 0.0 {
        0.0
    } else {
        value
    }
}

/// The selected clip of the current pass.
struct Clip {
    index: usize,
    fraction: f32,
    frames_per_second: Option<u8>,
    second_frames_per_second: Option<u8>,
    rate_bits: u32,
}

impl Store {
    /// Virtual +28 for one returned script. The caller owns the animator's
    /// +0x0c bit that skips this.
    pub fn tick(&mut self, id: NodeId, source: &mut impl Source, inputs: Inputs) -> Result<()> {
        let header = self
            .headers
            .get_mut(&id)
            .context("ticked script owner absent")?;
        ensure!(
            header.initializer_returned() && header.body_bound == Some(true),
            "script tick needs a returned initializer and its body"
        );
        ensure!(
            source.file() == header.file,
            "script tick file owner differs"
        );
        // Clip cache misses park the header stage; the factory's returned
        // stage is historical and stays.
        let stage = header.stage;
        let result = header.run_tick(source, inputs);
        header.stage = stage;
        result
    }
}

impl Header {
    fn run_tick(&mut self, source: &mut impl Source, inputs: Inputs) -> Result<()> {
        self.pass(source, inputs)?;
        let flags = self.word(0x20).context("script flags unknown")?;
        if flags & PLAYING != 0 && self.advance(source, inputs)? {
            self.pass(source, inputs)?;
        }
        Ok(())
    }

    fn clip(&mut self, source: &mut impl Source, inputs: Inputs) -> Result<Clip> {
        let mut trace = rate::Trace::new(rate::Inputs {
            current_file_data_available: true,
            ..inputs.rate
        });
        rate::evaluate(self, source, &mut trace)?;
        let rate_bits = trace
            .rate_bits
            .ok_or(Unreconstructed("pending clip for the script rate"))?;
        Ok(Clip {
            index: usize::try_from(trace.selected_index.context("rate clip absent")?)?,
            fraction: f32::from_bits(trace.fraction_bits.context("rate blend absent")?),
            frames_per_second: trace.first_fps,
            second_frames_per_second: trace.second_fps,
            rate_bits,
        })
    }

    fn halfword(&self, at: usize) -> Result<u16> {
        Ok(u16::from_be_bytes([
            self.byte(at).context("script halfword unknown")?,
            self.byte(at + 1).context("script halfword unknown")?,
        ]))
    }

    /// The declared clip range, or the animation's frame count without one.
    fn clip_span(&mut self, source: &mut impl Source, index: usize) -> Result<f32> {
        let range = self.clip_word(index, 0x18).context("clip range unknown")?;
        let declared = i32::from(range as u16 as i16) - i32::from((range >> 16) as u16 as i16);
        if declared > 0 {
            return Ok(declared as f32);
        }
        let mut lookup = position::Trace::new(u16::try_from(index)?);
        if !self.resolve_position_animation(source, &mut lookup)? {
            return Err(Unreconstructed("pending play clip").into());
        }
        Ok(f32::from(source.animation_frames(
            lookup.file.context("play clip file absent")?,
            lookup.binding.context("play clip metadata absent")?,
        )?))
    }

    /// `803256c0` with initflag0.
    fn pass(&mut self, source: &mut impl Source, inputs: Inputs) -> Result<()> {
        let clip = self.clip(source, inputs)?;
        let speed = f32::from_bits(self.word(0x2c).context("script speed unknown")?);
        let delta = ((f32::from_bits(clip.rate_bits) * speed)
            * f32::from_bits(inputs.component_speed_bits))
            * f32::from_bits(inputs.step_bits);
        ensure!(delta.is_finite(), "unsupported nonfinite script delta");
        if delta != 0.0 {
            let sign = if delta > 0.0 { 1i8 } else { -1i8 };
            if self.byte(0x77).map(|byte| byte as i8) != Some(sign) {
                let previous = self.word(0x28).context("script position unknown")?;
                let phase = self.word(0x80).context("script phase unknown")?;
                self.bytes[0x77] = Some(sign as u8);
                self.w(0x68, previous);
                self.w(0x84, phase);
            }
        }
        let duration = (source.duration()? as i32) as f32;
        if source.state_flags()? & EVENT_FLAGS != 0 {
            return Err(Unreconstructed("script event scan").into());
        }
        let phase = f32::from_bits(self.word(0x80).context("script phase unknown")?);
        let script_frame = unit(phase) * duration;

        let mut offset = 0u32;
        let mut selected = None;
        for _ in 0..inputs.maximum_entries {
            let entry = source.entry(offset)?;
            match entry.opcode {
                COMMAND_PLAY if f32::from(entry.start) <= script_frame => {
                    selected = Some((offset, entry.start));
                }
                COMMAND_PLAY | COMMAND_END => break,
                _ => {}
            }
            ensure!(entry.next > 0, "script command scan does not advance");
            offset = offset
                .checked_add(u32::from(entry.next))
                .context("script command offset overflow")?;
        }
        if let Some((offset, start)) = selected {
            if self.word(0x88) != Some(offset) {
                return Err(Unreconstructed("script play change").into());
            }
            self.position_clip(source, offset, start, script_frame, delta)?;
        }
        let phase = f32::from_bits(self.word(0x80).context("script phase unknown")?);
        self.w(0x84, unit(phase).to_bits());
        Ok(())
    }

    /// The position writes of `803256c0` for the retained play command.
    fn position_clip(
        &mut self,
        source: &mut impl Source,
        offset: u32,
        start: i16,
        script_frame: f32,
        delta: f32,
    ) -> Result<()> {
        ensure!(
            self.current_clip != ClipPointer::Null,
            "script has no clip storage"
        );
        let index = self.halfword(0x6c)?;
        let mut lookup = position::Trace::new(index);
        if !self.resolve_position_animation(source, &mut lookup)? {
            return Err(Unreconstructed("pending play clip").into());
        }
        let mut frame = script_frame - f32::from(start);
        if source.timing_flags(offset)? & 3 != 0 {
            return Err(Unreconstructed("script timing curve").into());
        }
        let resident = if lookup.body_bound == Some(true) {
            let file = lookup.file.context("play clip file absent")?;
            let binding = lookup.binding.context("play clip metadata absent")?;
            let fps = f32::from(source.animation_fps(file, binding)?);
            let script = f32::from_bits(source.script_fps()?);
            if script != fps {
                frame = (frame / script) * fps;
            }
            Some((file, binding))
        } else {
            None
        };
        let old = self.word(0x28).context("script position unknown")?;
        self.w(0x68, old);
        let span = f32::from(self.halfword(0x70)?);
        let flags = self.word(0x20).context("script flags unknown")?;
        let bounded = if flags & LOOPING != 0 {
            if span == 0.0 {
                0.0
            } else {
                (f64::from(frame) % f64::from(span)) as f32
            }
        } else if frame >= span {
            span
        } else if frame <= 0.0 {
            0.0
        } else {
            frame
        };
        let position = bounded / span;
        ensure!(position.is_finite(), "unsupported nonfinite clip position");
        self.w(0x28, position.to_bits());
        if flags & PLAYING != 0
            && delta != 0.0
            && let Some((file, binding)) = resident
            && source.consumer_flags(file, binding)? & ROOT_MOTION != 0
        {
            return Err(Unreconstructed("playing clip root motion").into());
        }
        Ok(())
    }

    /// `803269d0`. Returns whether the script pass runs again.
    fn advance(&mut self, source: &mut impl Source, inputs: Inputs) -> Result<bool> {
        let clip = self.clip(source, inputs)?;
        // 80321f50 returns zero without a clip body and nothing advances.
        let Some(fps) = clip.frames_per_second else {
            return Ok(false);
        };
        let mut fps = f32::from(fps);
        let mut span = self.clip_span(source, clip.index)?;
        // 80321f50: two selected clips blend their spans and frame rates.
        if clip.fraction != 0.0 {
            let next = clip
                .index
                .checked_add(1)
                .context("blended clip index overflow")?;
            if let Some(next_fps) = clip.second_frames_per_second {
                let next_span = self.clip_span(source, next)?;
                span += clip.fraction * (next_span - span);
                fps += clip.fraction * (f32::from(next_fps) - fps);
            }
        }
        let speed = f32::from_bits(self.word(0x2c).context("script speed unknown")?);
        let rate = speed * (fps / inputs.rate.baseline as f32);
        let result = advance_phase(PhaseInputs {
            phase_bits: self.word(0x80).context("script phase unknown")?,
            script_duration_raw: source.duration()?,
            first_animation_frames: self.halfword(0x70)?,
            selected_span_bits: span.to_bits(),
            selected_rate_bits: rate.to_bits(),
            child_flags_raw: self.word(0x20).context("script flags unknown")?,
            component_speed_bits: inputs.component_speed_bits,
            scaled_step_bits: inputs.step_bits,
        })?;
        self.store_phase(result.phase_bits);
        self.w(0x20, result.child_flags_raw);
        Ok(result.reprocess_script)
    }
}
