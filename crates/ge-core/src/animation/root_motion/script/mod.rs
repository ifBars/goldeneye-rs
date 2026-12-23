//! Script-node root sample: node virtual +0x30 of the script vtables
//! (`80591d40`, `80591d7c` → `80322e70`), with its root-frame helpers
//! `802e0fd0` (integer frame), `802e1260` (fractional frame), `802e0730` (stored
//! end record) and `802e15e0` (format post-process). Static SJBE52 revision-zero
//! evidence only; synthetic tests are the only claims. Nothing here is live.
//!
//! The integer-frame root is the existing type-102 decoder (`8029bb00`,
//! [`frame::decode`]) restricted to bone 0, plus the body root bias. A
//! fractional frame uses the cached-pair path when the caller proves both
//! chunks, or the distinct direct decoder [`frame::decode_fractional`] when it
//! proves they are absent. Unknown cache state remains a pause.
use super::{NO_SAMPLE, NodeSampler, Request, RootSample};
use crate::animation::clip;
use crate::animation::frame;
use crate::animation::rotation::{
    Quaternion, euler_order4_quaternion, interpolate, quaternion_euler_order4,
};
use crate::animation::scratch::evaluation::Read;
use anyhow::{Context, Result, bail, ensure};

/// Result byte of a script node that wrote its records.
pub const SAMPLED: u8 = 4;
/// `806e9e38`: integer divisor of the frame-rate byte. Initialized 60 and
/// never stored by any r13-relative write in the image.
pub const SOURCE_FRAME_RATE_DIVISOR: u32 = 60;
/// `806ea02c`: minimum loop-delta application count (1, never stored).
const SOURCE_MINIMUM_LOOPS: i32 = 1;
/// `806ea028` / `806ea024`: position clamp (1.0 / 0.0, never stored).
const POSITION_MAX: f32 = 1.0;
const POSITION_MIN: f32 = 0.0;
/// `806f2194` / `806f21ac` / `806f21a8` half-frame snap constants.
const SNAP_LOW: f32 = f32::from_bits(0x3c23_d70a);
const SNAP_HIGH: f32 = f32::from_bits(0x3efa_e148);
const HALF: f32 = 0.5;
/// `806e9e90`: rotation order per format rotation field (fmt & 0x3800) >> 11.
const FORMAT_ORDER: [u8; 8] = [4, 4, 4, 4, 7, 3, 5, 4];

/// Explicit pause points. Each names the unreconstructed or unknown input the
/// source would read next; no record is committed past it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    /// The vtable +0x30 entry of this node class is not reconstructed
    /// (`80591e00` → `80329230`).
    NodeClass,
    /// `806e9e74` is not known for this call (see [`StepGlobals`]).
    TickScale,
    /// child+0x60 pointee, child+0x74 count or a reached key is unknown.
    Selection,
    /// The clip record's descriptor/body residency is not resolved.
    ClipBody,
    /// child+0x72 format halfword is unknown while child flag 0x100 selects it.
    ChildFormat,
    /// `start + position` is negative (the source `80323950` path).
    NegativeFrame,
    /// An integer frame outside the decoded body.
    FrameRange,
    /// Root bone 0 has no packed translation channel; the native decode would
    /// leave its translation output unwritten.
    RootTranslation,
    /// body+0x38 component 0 (frame-zero rotation) is unknown.
    FrameZeroRotation,
    /// A fractional frame whose cached chunk state is unknown.
    ChunkState,
    /// A format rotation field selecting an order other than four.
    RotationOrder(u8),
    /// Format bit 0x4000 with a present body component 1 (`802e0820`), or an
    /// unknown component.
    TranslationAdjust,
}

/// The two step globals. `tick_scale_bits` is `806e9e74`: `802cada0(rate)`
/// writes `60 / rate * timescale`, `802cae70` rescales it, and around the
/// player update `80104810` stores `player+0x578 * 60` (restored by
/// `80104860`); `80153cdc` zeroes it around one virtual call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepGlobals {
    pub frame_rate_divisor: u32,
    pub tick_scale_bits: Read<u32>,
}

/// Resident animation body fields the root helpers read.
#[derive(Debug, Clone, Copy)]
pub struct RootBody<'a> {
    /// Host identity for chunk-state queries (never an address).
    pub key: u64,
    /// body+0xc frame-rate byte.
    pub frame_rate: u8,
    /// body+0xe frame count.
    pub frames: u16,
    /// body+0x10 halfword (format bits & 0x7f00).
    pub format: u16,
    /// body+0x14 rotation channel count.
    pub rotation_count: u8,
    pub translation_mask: [u32; 4],
    pub auxiliary_count: u16,
    /// body+0x8c/+0x90/+0x94.
    pub root_bias_bits: [u32; 3],
    /// body+0x70..+0x7c stored end rotation.
    pub end_rotation_bits: [u32; 4],
    /// body+0x80..+0x88 stored end translation.
    pub end_translation_bits: [u32; 3],
    /// body+0x38 word bit 0: frame 0 uses the stored component-0 rotation.
    pub frame_zero_component: bool,
    pub frame_zero_rotation_bits: Read<[u32; 4]>,
    /// body+0x38 component 1 presence (format bit 0x4000 consumer).
    pub adjust_component: Read<bool>,
    pub payload: &'a [u8],
}

impl RootBody<'_> {
    fn layout(&self) -> frame::Layout {
        frame::Layout {
            frame_count: self.frames,
            rotation_count: self.rotation_count,
            translation_mask: self.translation_mask,
            auxiliary_count: self.auxiliary_count,
        }
    }
    fn bias(&self) -> [f32; 3] {
        self.root_bias_bits.map(f32::from_bits)
    }
}

/// One clip record (child+0x5c + 0x1c·i) after `802ecd80`.
#[derive(Debug, Clone, Copy)]
pub enum ClipBody<'a> {
    Resident(RootBody<'a>),
    /// Source NULL body: the node returns 8.
    Null,
    Pending,
}

#[derive(Debug, Clone, Copy)]
pub struct ClipRoot<'a> {
    /// Record +0x18 / +0x1a signed frame range.
    pub start: i16,
    pub end: i16,
    pub body: ClipBody<'a>,
}

/// One script node snapshot as `80322e70` reads it.
#[derive(Debug, Clone)]
pub struct ScriptNode<'a> {
    /// child+0x0c → +0x24 is non-NULL.
    pub descriptor: bool,
    /// child+0x20.
    pub flags: u32,
    /// child+0x28 normalized position.
    pub position_bits: u32,
    /// child+0x72 halfword; read only with child flag 0x100.
    pub format: Read<u16>,
    /// child+0x60 pointee (blend coordinate).
    pub coordinate_bits: Read<u32>,
    /// Clip keys (+0x14) per record; Unknown pauses only when reached.
    pub keys: &'a [Read<u32>],
    pub clips: &'a [ClipRoot<'a>],
}

/// Host fact for `802e1260`'s cached pair path: Known(true) when frame i's
/// body+0x98 chunk entry exists with its valid byte set and `802e1d70` yields
/// frame i+1's chunk. Known(false) selects the direct decoder `8029ca30`.
pub trait ChunkState {
    fn cached_pair(&mut self, body: u64, frame: i32) -> Read<bool>;
}

/// Per-call evidence (bounded).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trace {
    pub clips: usize,
    pub decodes: usize,
    pub unverified_rotations: usize,
    pub positions: Vec<u32>,
}

type Reached<T> = std::result::Result<T, Boundary>;

const IDENTITY: RootSample = RootSample::IDENTITY;

/// Source `80322e70`. Writes identity records for every requested selector
/// first (as the source does before any gate), then returns 4, 8, or a pause.
pub fn sample(
    node: &ScriptNode<'_>,
    request: &Request,
    globals: StepGlobals,
    chunks: &mut dyn ChunkState,
    budget: frame::Budget,
    out: &mut [Option<RootSample>],
    trace: &mut Trace,
) -> Result<Reached<u8>> {
    let records = if request.flags & 0x80 != 0 { 1 } else { 2 };
    ensure!(
        request.selectors.len() == records && out.len() == records,
        "unsupported selector count for script root sample flags"
    );
    out.fill(Some(IDENTITY));
    if !node.descriptor {
        return Ok(Ok(SAMPLED));
    }
    let Read::Known(coordinate) = node.coordinate_bits else {
        return Ok(Err(Boundary::Selection));
    };
    let Some(selection) = clip::select_lazy(
        node.keys.len(),
        |i| {
            Ok(match node.keys.get(i).context("clip key out of range")? {
                Read::Known(bits) => Some(*bits),
                Read::Unknown => None,
            })
        },
        clip::BlendInputs {
            scalar_bits: coordinate,
            child_flags_raw: node.flags,
            component_flags_raw: request.animator_byte_135,
        },
        clip::BlendConstants::source_initial(),
        budget.keys,
    )?
    else {
        return Ok(Err(Boundary::Selection));
    };
    let fraction = f32::from_bits(selection.fraction_bits);
    let clip_count = 1 + usize::from(selection.second_index.is_some());
    let mut temp = [[IDENTITY; 2]; 2];
    let mut written = 0;
    // Source-shaped: clip c indexes both the record list and temp lanes.
    #[allow(clippy::needless_range_loop)]
    for c in 0..clip_count {
        let record = node
            .clips
            .get(selection.source_index + c)
            .context("selected clip record out of range")?;
        let body = match record.body {
            ClipBody::Resident(body) => body,
            ClipBody::Null => return Ok(Ok(NO_SAMPLE)),
            ClipBody::Pending => return Ok(Err(Boundary::ClipBody)),
        };
        trace.clips += 1;
        let format = match format(node, request.flags, &body) {
            Ok(f) => f,
            Err(b) => return Ok(Err(b)),
        };
        let clip = Clip::new(record, body, node, request, globals, format)?;
        let clip = match clip {
            Ok(c) => c,
            Err(b) => return Ok(Err(b)),
        };
        written = 0;
        // f29 (the step carried for the negative path) is not modelled:
        // that path pauses at Boundary::NegativeFrame.
        let mut limit = clip.limit;
        for (i, &selector) in request.selectors.iter().enumerate() {
            if selector == 0 {
                break;
            }
            let mut id = selector;
            if node.flags & 1 != 0 && request.flags & 0x40 != 0 {
                id += 1;
            }
            written = i + 1;
            if format == 0 {
                temp[i][c] = IDENTITY;
                continue;
            }
            let mut position = clip.current;
            if id == 3 {
                position = clip.current + clip.step;
                limit = clip.last;
            } else if id == 1 {
                position = clip.current - clip.step;
                if position < 0.0 {
                    position = 0.0;
                }
            }
            let mut rec = match clip.record(node.flags, position, limit, chunks, budget, trace)? {
                Ok(r) => r,
                Err(b) => return Ok(Err(b)),
            };
            rec.translation[3] = 0.0;
            if node.flags & 0x1000 != 0 {
                rec.translation[0] = -rec.translation[0];
                rec.rotation[1] = -rec.rotation[1];
                rec.rotation[2] = -rec.rotation[2];
            }
            temp[i][c] = rec;
        }
    }
    for i in 0..written {
        out[i] = Some(if clip_count == 1 {
            temp[i][0]
        } else {
            let (a, b) = (temp[i][0], temp[i][1]);
            RootSample {
                translation: std::array::from_fn(|l| {
                    (b.translation[l] - a.translation[l]).mul_add(fraction, a.translation[l])
                }),
                rotation: interpolate(a.rotation, b.rotation, fraction),
            }
        });
    }
    Ok(Ok(SAMPLED))
}

/// Format field r20: request 0x8000, child 0x100 (+0x72) or body +0x10.
fn format(node: &ScriptNode<'_>, flags: u32, body: &RootBody<'_>) -> Reached<u32> {
    if flags & 0x8000 != 0 {
        return Ok(flags & 0x7f00);
    }
    if node.flags & 0x100 != 0 {
        return match node.format {
            Read::Known(f) => Ok(u32::from(f) & 0x7f00),
            Read::Unknown => Err(Boundary::ChildFormat),
        };
    }
    Ok(u32::from(body.format) & 0x7f00)
}

/// Per-clip derived values, in the source's single-precision order.
struct Clip<'a> {
    body: RootBody<'a>,
    format: u32,
    start: i32,
    /// r18: start + span.
    end: i32,
    current: f32,
    step: f32,
    last: f32,
    limit: f32,
}

impl<'a> Clip<'a> {
    fn new(
        record: &ClipRoot<'_>,
        body: RootBody<'a>,
        node: &ScriptNode<'_>,
        request: &Request,
        globals: StepGlobals,
        format: u32,
    ) -> Result<Reached<Self>> {
        let start = i32::from(record.start);
        let mut span = i32::from(record.end) - start;
        if span == 0 {
            span = i32::from(body.frames);
        }
        let end = start + span;
        let last = (end - 1) as f32;
        let raw = f32::from_bits(node.position_bits);
        ensure!(raw.is_finite(), "unsupported nonfinite script position");
        // The source's ordered compares (806ea028 then 806ea024); finite only.
        #[allow(clippy::manual_clamp)]
        let clamped = if raw >= POSITION_MAX {
            POSITION_MAX
        } else if raw <= POSITION_MIN {
            POSITION_MIN
        } else {
            raw
        };
        let mut current = clamped * span as f32;
        let rem = (f64::from(current) % f64::from(HALF)) as f32;
        if rem < SNAP_LOW {
            current -= rem;
        } else if rem > SNAP_HIGH {
            current = HALF + (current - rem);
        }
        ensure!(
            globals.frame_rate_divisor != 0,
            "unsupported zero frame-rate divisor"
        );
        let rate = f32::from(body.frame_rate) / globals.frame_rate_divisor as f32;
        let mut step = f32::from_bits(request.animator_108_bits) * rate;
        let limit = last - step;
        if request.flags & 0x80 == 0 {
            let Read::Known(scale) = globals.tick_scale_bits else {
                return Ok(Err(Boundary::TickScale));
            };
            step *= f32::from_bits(scale);
        }
        ensure!(step.is_finite(), "unsupported nonfinite script root step");
        Ok(Ok(Self {
            body,
            format,
            start,
            end,
            current,
            step,
            last,
            limit,
        }))
    }

    /// One selector's record before the tail (w clear, mirror).
    fn record(
        &self,
        node_flags: u32,
        offset: f32,
        limit: f32,
        chunks: &mut dyn ChunkState,
        budget: frame::Budget,
        trace: &mut Trace,
    ) -> Result<Reached<RootSample>> {
        let mut position = self.start as f32 + offset;
        if position.is_nan() || position < 0.0 {
            return Ok(Err(Boundary::NegativeFrame));
        }
        if node_flags & 1 == 0 {
            position = if position >= self.last {
                if position <= self.last {
                    position
                } else {
                    self.last
                }
            } else if position <= limit {
                position
            } else {
                limit
            };
        }
        if trace.positions.len() < 16 {
            trace.positions.push(position.to_bits());
        }
        let body = &self.body;
        if position <= self.last {
            return fractional(body, position, self.format, chunks, budget, trace);
        }
        let end = self.end as f32;
        let a = end_record(body, self.format)?;
        let Ok(a) = a else { return Ok(a) };
        if position < end {
            // 80323508: lerp the stored end record toward the last frame.
            let b = integer(body, self.end - 1, self.format, budget, trace)?;
            let Ok(mut b) = b else { return Ok(b) };
            b.translation[3] = 0.0;
            let t = end - position;
            return Ok(Ok(RootSample {
                translation: std::array::from_fn(|l| {
                    (b.translation[l] - a.translation[l]).mul_add(t, a.translation[l])
                }),
                rotation: interpolate(a.rotation, b.rotation, t),
            }));
        }
        // 803235fc: whole-loop delta (end record relative to frame 0).
        let b = integer(body, 0, self.format, budget, trace)?;
        let Ok(b) = b else { return Ok(b) };
        let delta = RootSample {
            translation: std::array::from_fn(|l| a.translation[l] - b.translation[l]),
            rotation: product_conjugate(a.rotation, b.rotation),
        };
        let span = (self.end - self.start) as f32;
        let wrapped = if span == 0.0 {
            0.0
        } else {
            (f64::from(offset) % f64::from(span)) as f32
        };
        let r = fractional(
            body,
            self.start as f32 + wrapped,
            self.format,
            chunks,
            budget,
            trace,
        )?;
        let Ok(mut rec) = r else { return Ok(r) };
        // Source count: max(806ea02c, trunc(f28 - trunc(f28))).
        let whole = offset.trunc();
        let loops = SOURCE_MINIMUM_LOOPS.max((offset - whole).trunc() as i32);
        for _ in 0..loops {
            rec.translation = std::array::from_fn(|l| rec.translation[l] + delta.translation[l]);
            rec.rotation = product(rec.rotation, delta.rotation);
        }
        Ok(Ok(rec))
    }
}

/// `802e1260`: integer frames decode directly; fractional frames use the
/// cached pair when present or `8029ca30` when absent.
fn fractional(
    body: &RootBody<'_>,
    position: f32,
    format: u32,
    chunks: &mut dyn ChunkState,
    budget: frame::Budget,
    trace: &mut Trace,
) -> Result<Reached<RootSample>> {
    let whole = position.trunc() as i32;
    let fraction = position - whole as f32;
    if fraction == 0.0 {
        return integer(body, whole, format, budget, trace);
    }
    match chunks.cached_pair(body.key, whole) {
        Read::Unknown => return Ok(Err(Boundary::ChunkState)),
        Read::Known(false) => {
            let mut rec = match decoded_fractional(body, position, budget, trace)? {
                Ok(r) => r,
                Err(b) => return Ok(Err(b)),
            };
            return Ok(post_process(body, &mut rec, format)?.map(|()| rec));
        }
        Read::Known(true) => {}
    }
    let a = decoded(body, whole, budget, trace)?;
    let Ok(a) = a else { return Ok(a) };
    let b = decoded(body, whole + 1, budget, trace)?;
    let Ok(b) = b else { return Ok(b) };
    let mut rec = RootSample {
        translation: std::array::from_fn(|l| {
            (b.translation[l] - a.translation[l]).mul_add(fraction, a.translation[l])
        }),
        rotation: interpolate(a.rotation, b.rotation, fraction),
    };
    Ok(post_process(body, &mut rec, format)?.map(|()| rec))
}

/// Bone 0 of the direct decoder `8029ca30`, followed by the caller's separate
/// root-bias add. Translation interpolation inside the decoder is deliberately
/// unfused; this must not be replaced by the cached-pair path above.
fn decoded_fractional(
    body: &RootBody<'_>,
    position: f32,
    budget: frame::Budget,
    trace: &mut Trace,
) -> Result<Reached<RootSample>> {
    if body.translation_mask[0] & 1 == 0 {
        return Ok(Err(Boundary::RootTranslation));
    }
    let decoded = frame::decode_fractional(
        body.payload,
        body.layout(),
        position.to_bits(),
        [1, 0, 0, 0],
        budget,
    )?;
    trace.decodes += 1;
    trace.unverified_rotations += usize::from(decoded.has_unverified_sqrt());
    let t = decoded
        .translations
        .first()
        .filter(|t| t.bone_index == 0)
        .context("root translation absent from fractional decode")?
        .translation_bits
        .map(f32::from_bits);
    let q = decoded
        .rotations
        .first()
        .filter(|r| r.bone_index == 0)
        .context("root rotation absent from fractional decode")?
        .quaternion_bits
        .map(f32::from_bits);
    let bias = body.bias();
    Ok(Ok(RootSample {
        translation: [t[0] + bias[0], t[1] + bias[1], t[2] + bias[2], t[3]],
        rotation: q,
    }))
}

/// `802e0fd0` followed by its `802e15e0` post-process.
fn integer(
    body: &RootBody<'_>,
    frame_index: i32,
    format: u32,
    budget: frame::Budget,
    trace: &mut Trace,
) -> Result<Reached<RootSample>> {
    let bias = body.bias();
    let mut rec = if frame_index == 0 && body.frame_zero_component {
        let Read::Known(q) = body.frame_zero_rotation_bits else {
            return Ok(Err(Boundary::FrameZeroRotation));
        };
        RootSample {
            translation: [bias[0], bias[1], bias[2], 0.0],
            rotation: q.map(f32::from_bits),
        }
    } else if body.rotation_count == 0 {
        RootSample {
            translation: [bias[0], bias[1], bias[2], 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        }
    } else {
        // The cached chunk root (802e0db0) and the direct decode carry the
        // same biased bone-0 values, so both branches decode here.
        match decoded(body, frame_index, budget, trace)? {
            Ok(r) => r,
            Err(b) => return Ok(Err(b)),
        }
    };
    Ok(post_process(body, &mut rec, format)?.map(|()| rec))
}

/// Bone 0 of `8029bb00` plus the root bias (four lanes; bias w is zero).
fn decoded(
    body: &RootBody<'_>,
    frame_index: i32,
    budget: frame::Budget,
    trace: &mut Trace,
) -> Result<Reached<RootSample>> {
    if frame_index < 0 || frame_index >= i32::from(body.frames) {
        return Ok(Err(Boundary::FrameRange));
    }
    if body.translation_mask[0] & 1 == 0 {
        return Ok(Err(Boundary::RootTranslation));
    }
    let decoded = frame::decode(
        body.payload,
        body.layout(),
        frame_index as u32,
        [1, 0, 0, 0],
        budget,
    )?;
    trace.decodes += 1;
    trace.unverified_rotations += usize::from(decoded.has_unverified_sqrt());
    let t = decoded
        .translations
        .first()
        .filter(|t| t.bone_index == 0)
        .context("root translation absent from decode")?
        .translation_bits
        .map(f32::from_bits);
    let q = decoded
        .rotations
        .first()
        .filter(|r| r.bone_index == 0)
        .context("root rotation absent from decode")?
        .quaternion_bits
        .map(f32::from_bits);
    let bias = body.bias();
    Ok(Ok(RootSample {
        translation: [t[0] + bias[0], t[1] + bias[1], t[2] + bias[2], t[3] + 0.0],
        rotation: q,
    }))
}

/// `802e0730` then `802e15e0`.
fn end_record(body: &RootBody<'_>, format: u32) -> Result<Reached<RootSample>> {
    let t = body.end_translation_bits.map(f32::from_bits);
    let mut rec = RootSample {
        translation: [t[0], t[1], t[2], 0.0],
        rotation: body.end_rotation_bits.map(f32::from_bits),
    };
    Ok(post_process(body, &mut rec, format)?.map(|()| rec))
}

/// `802e15e0(body, record, 4, format)`.
fn post_process(body: &RootBody<'_>, rec: &mut RootSample, format: u32) -> Result<Reached<()>> {
    match format & 0x700 {
        0x700 => {}
        0 => rec.translation = [0.0, 0.0, 0.0, 1.0],
        t => {
            for (lane, bit) in [(0, 0x100), (1, 0x200), (2, 0x400)] {
                if t & bit == 0 {
                    rec.translation[lane] = 0.0;
                }
            }
        }
    }
    match format & 0x3800 {
        0x3800 => {}
        0 => rec.rotation = [0.0, 0.0, 0.0, 1.0],
        r => {
            let order = FORMAT_ORDER[(r >> 11) as usize];
            if order != 4 {
                return Ok(Err(Boundary::RotationOrder(order)));
            }
            let mut euler = quaternion_euler_order4(rec.rotation);
            for (lane, bit) in [(0, 0x800), (1, 0x1000), (2, 0x2000)] {
                if r & bit == 0 {
                    euler[lane] = 0.0;
                }
            }
            rec.rotation = euler_order4_quaternion(euler)?;
        }
    }
    if format & 0x4000 != 0 {
        match body.adjust_component {
            Read::Known(false) => {}
            _ => return Ok(Err(Boundary::TranslationAdjust)),
        }
    }
    Ok(Ok(()))
}

/// `a ⊗ conj(b)` in the source add order at `80323634`.
fn product_conjugate(a: Quaternion, b: Quaternion) -> Quaternion {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = [-b[0], -b[1], -b[2], b[3]];
    let x = (ay * bz + (aw * bx + ax * bw)) - az * by;
    let y = (az * bx + (aw * by + ay * bw)) - ax * bz;
    let z = (ax * by + (aw * bz + az * bw)) - ay * bx;
    let w = ((aw * bw - ax * bx) - ay * by) - az * bz;
    [x, y, z, w]
}

/// `r ⊗ d` in the source add order at `803238b8`.
fn product(r: Quaternion, d: Quaternion) -> Quaternion {
    let [rx, ry, rz, rw] = r;
    let [dx, dy, dz, dw] = d;
    let x = (ry * dz + (rw * dx + rx * dw)) - rz * dy;
    let y = (rz * dx + (rw * dy + ry * dw)) - rx * dz;
    let z = (rx * dy + (rw * dz + rz * dw)) - ry * dx;
    let w = ((rw * dw - rx * dx) - ry * dy) - rz * dz;
    [x, y, z, w]
}

/// Node classes behind vtable +0x30.
pub enum NodeView<'a> {
    /// Base `800eb1a0`: returns 8.
    Base,
    Script(ScriptNode<'a>),
    /// Any class whose +0x30 entry is not reconstructed.
    Other,
}

/// Host lookup from a slot head handle to its node snapshot.
pub trait ScriptNodes<N> {
    fn node(&self, node: &N) -> Result<NodeView<'_>>;
}

/// [`NodeSampler`] over base and script nodes. A pause aborts the outer
/// sampler with an error and is retained in [`Sampler::pending`]; no partial
/// root motion is returned for that tick.
pub struct Sampler<'a, S, C> {
    pub nodes: &'a S,
    pub chunks: &'a mut C,
    pub globals: StepGlobals,
    pub budget: frame::Budget,
    pub trace: Trace,
    pub pending: Option<Boundary>,
}

impl<N, S: ScriptNodes<N>, C: ChunkState> NodeSampler<N> for Sampler<'_, S, C> {
    fn sample(
        &mut self,
        node: &N,
        request: &Request,
        out: &mut [Option<RootSample>],
    ) -> Result<u8> {
        let view = self.nodes.node(node)?;
        let result = match view {
            NodeView::Base => return Ok(NO_SAMPLE),
            NodeView::Other => Err(Boundary::NodeClass),
            NodeView::Script(script) => sample(
                &script,
                request,
                self.globals,
                self.chunks,
                self.budget,
                out,
                &mut self.trace,
            )?,
        };
        match result {
            Ok(byte) => Ok(byte),
            Err(boundary) => {
                self.pending = Some(boundary);
                bail!("script root sample paused at {boundary:?}")
            }
        }
    }
}

#[cfg(test)]
mod tests;
