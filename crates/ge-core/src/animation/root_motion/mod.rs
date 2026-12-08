//! Animator root-motion sampling, reconstructed from static SJBE52 revision
//! zero evidence: the outer channel sampler `80307aa0` and the active-slot
//! blend `80307790`.
//!
//! Each active physical slot's head node answers node virtual +0x30 with root
//! samples for the requested time selectors. The script implementation of that
//! virtual (`80322e70`) is [`script`], adapted through [`script::Sampler`];
//! the base node implementation (`800eb1a0`) is the explicit [`NO_SAMPLE`]
//! result. Nothing here is registered as live gameplay.
use crate::animation::rotation::{
    self, Quaternion, euler_order4_quaternion, interpolate, quaternion_euler_order4,
};
use crate::animation::transform::quaternion_matrix;
use crate::movement::math::{self, Vec4};
use crate::navigation::angle_difference;
use anyhow::{Result, ensure};

pub mod script;

/// Result byte of a node that produced no root sample (base `800eb1a0`, and
/// the script path without a resolved clip). The slot blend skips it.
pub const NO_SAMPLE: u8 = 8;
/// Closeness limit used by both identity tests in `80307aa0`.
const NEAR: f32 = f32::from_bits(0x3a83_126f);
const WEIGHT_GATE: f32 = NEAR;

/// Request flag bits passed in the outer call's sixth argument.
pub const FLAG_EULER_DIFFERENCE: u32 = 1;
pub const FLAG_LOCAL_TRANSLATION: u32 = 2;
pub const FLAG_COMPONENT_SCALE: u32 = 4;
pub const FLAG_SHIFTED_SELECTOR: u32 = 0x40;
pub const FLAG_SINGLE_SAMPLE: u32 = 0x80;

/// One root sample: translation lanes then a rotation quaternion (x, y, z, w),
/// the 0x20-byte record the sampler and nodes exchange.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RootSample {
    pub translation: Vec4,
    pub rotation: Quaternion,
}

impl RootSample {
    /// Source initial record: zero translation and identity rotation.
    pub const IDENTITY: Self = Self {
        translation: [0.; 4],
        rotation: [0., 0., 0., 1.],
    };
}

/// The request block `80307790` builds on its stack for node virtual +0x30.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub flags: u32,
    /// Animator byte +0x135.
    pub animator_byte_135: u8,
    /// Time selectors from the table at `805505b8`: 1, 2 or 3. Their meaning is
    /// owned by the node implementation; see docs/locomotion-root-motion.md.
    pub selectors: Vec<u32>,
    /// Animator +0x108 raw bits.
    pub animator_108_bits: u32,
}

/// One physical slot header as `80307790` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotHeader<N> {
    /// +0x138 + 0x20*i: list head; None for NULL.
    pub head: Option<N>,
    /// +0x144 + 0x20*i raw weight bits.
    pub weight_bits: u32,
    /// +0x148 + 0x20*i: first bone-mask word; only bit 0 gates sampling.
    pub mask_word0: u32,
}

/// Animator fields read by the sampler.
#[derive(Debug, Clone, PartialEq)]
pub struct Animator<N> {
    /// +0x130 active slot count.
    pub active_count: u8,
    pub slots: [SlotHeader<N>; 4],
    pub byte_135: u8,
    pub word_108_bits: u32,
    /// +0x8c bit 1 enables the component translation scale with flag 4.
    pub byte_8c: u8,
    /// +0xe8..+0xf4 component scale lanes.
    pub scale: Vec4,
}

/// Node virtual +0x30. When the result is not [`NO_SAMPLE`] the node must have
/// written every requested record; an unwritten blend record is unsupported
/// because the source reads uninitialized stack there.
pub trait NodeSampler<N> {
    fn sample(&mut self, node: &N, request: &Request, out: &mut [Option<RootSample>])
    -> Result<u8>;
}

/// Source `80307790`: initialize every record to identity, then visit active
/// slots in order. The first sampling slot writes directly; each later one is
/// blended in with its own weight. Returns the first sampling attempt's byte
/// (the last one tried while results stayed [`NO_SAMPLE`]), or [`NO_SAMPLE`].
pub fn sample_slots<N>(
    animator: &Animator<N>,
    nodes: &mut dyn NodeSampler<N>,
    flags: u32,
    selectors: &[u32],
) -> Result<(u8, Vec<RootSample>)> {
    ensure!(
        usize::from(animator.active_count) <= animator.slots.len(),
        "unsupported animator active slot count beyond four physical slots"
    );
    let request = Request {
        flags,
        animator_byte_135: animator.byte_135,
        selectors: selectors.to_vec(),
        animator_108_bits: animator.word_108_bits,
    };
    let count = selectors.len();
    let mut out = vec![RootSample::IDENTITY; count];
    let mut result = NO_SAMPLE;
    let mut sampled = false;
    for slot in &animator.slots[..usize::from(animator.active_count)] {
        let weight = f32::from_bits(slot.weight_bits);
        if weight < WEIGHT_GATE || slot.mask_word0 & 1 == 0 {
            continue;
        }
        let Some(head) = &slot.head else { continue };
        let mut written: Vec<Option<RootSample>> = out.iter().copied().map(Some).collect();
        if !sampled {
            result = nodes.sample(head, &request, &mut written)?;
            // Direct writes into the output stay even when the byte is 8.
            for (target, record) in out.iter_mut().zip(&written) {
                *target = record
                    .ok_or_else(|| anyhow::anyhow!("node cleared a direct root-sample record"))?;
            }
            sampled = result != NO_SAMPLE;
            continue;
        }
        written.fill(None);
        if nodes.sample(head, &request, &mut written)? == NO_SAMPLE {
            continue;
        }
        for (target, record) in out.iter_mut().zip(&written) {
            let record = record.ok_or_else(|| {
                anyhow::anyhow!(
                    "unsupported unwritten blend root sample (source stack is uninitialized)"
                )
            })?;
            let base = *target;
            target.translation = std::array::from_fn(|i| {
                (record.translation[i] - base.translation[i]).mul_add(weight, base.translation[i])
            });
            target.rotation = interpolate(base.rotation, record.rotation, weight);
        }
    }
    Ok((result, out))
}

/// Selector table at `805505b8`.
const SINGLE: [[u32; 1]; 3] = [[2], [1], [3]];
const PAIR_CURRENT: [u32; 2] = [2, 3];
const PAIR_PREVIOUS: [u32; 2] = [1, 2];

fn near(a: &Quaternion, b: &Quaternion) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < NEAR)
}

/// Source `80307aa0(animator, out, channel, flags)`. Returns the slot-blend
/// byte and the output record (translation delta, rotation delta quaternion).
pub fn sample_root_motion<N>(
    animator: &Animator<N>,
    nodes: &mut dyn NodeSampler<N>,
    channel: u32,
    flags: u32,
) -> Result<(u8, RootSample)> {
    let (selectors, flags, reference): (&[u32], u32, usize) = match channel {
        0..=2 => {
            let (result, out) = sample_slots(
                animator,
                nodes,
                flags | FLAG_SINGLE_SAMPLE,
                &SINGLE[channel as usize],
            )?;
            return Ok((result, out[0]));
        }
        3 => (&PAIR_CURRENT, flags, 0),
        4 => (&PAIR_PREVIOUS, flags, 1),
        5 => (&PAIR_PREVIOUS, flags | FLAG_SHIFTED_SELECTOR, 1),
        _ => return Ok((NO_SAMPLE, RootSample::IDENTITY)),
    };
    let (result, samples) = sample_slots(animator, nodes, flags, selectors)?;
    let (first, second) = (samples[0], samples[1]);
    let mut out = RootSample {
        translation: std::array::from_fn(|i| second.translation[i] - first.translation[i]),
        rotation: [0., 0., 0., 1.],
    };
    if !near(&first.rotation, &second.rotation) {
        out.rotation = if flags & FLAG_EULER_DIFFERENCE != 0 {
            let a = quaternion_euler_order4(first.rotation);
            let b = quaternion_euler_order4(second.rotation);
            let z = angle_difference(a[2], b[2]);
            let y = angle_difference(a[1], b[1]);
            let x = angle_difference(a[0], b[0]);
            euler_order4_quaternion([x, y, z, 0.])?
        } else {
            product_with_conjugate(second.rotation, first.rotation)
        };
    }
    if flags & FLAG_COMPONENT_SCALE != 0 && animator.byte_8c & 2 != 0 {
        out.translation = std::array::from_fn(|i| out.translation[i] * animator.scale[i]);
    }
    if flags & FLAG_LOCAL_TRANSLATION != 0 {
        let q = samples[reference].rotation;
        if !near(&q, &[0., 0., 0., 1.]) {
            let inverse = [-q[0], -q[1], -q[2], q[3]].map(f32::to_bits);
            let matrix = quaternion_matrix(inverse).map(f32::from_bits);
            out.translation = math::transform(&matrix, out.translation);
        }
    }
    Ok((result, out))
}

/// The scalar product at `80307d74`: `b ⊗ conj(a)`, in its source add order.
fn product_with_conjugate(b: Quaternion, a: Quaternion) -> Quaternion {
    let [px, py, pz, pw] = [-a[0], -a[1], -a[2], a[3]];
    let [bx, by, bz, bw] = b;
    let x = ((bw * px + bx * pw) + by * pz) - bz * py;
    let y = ((bw * py + by * pw) + bz * px) - bx * pz;
    let z = ((bw * pz + bz * pw) + bx * py) - by * px;
    let w = ((bw * pw - bx * px) - by * py) - bz * pz;
    [x, y, z, w]
}

/// The caller `80101dc0` converts the delta rotation with `8036da60(q, out, 4)`
/// before dividing by frame time. Returns (translation, Euler order four).
pub fn locomotion_delta(sample: &RootSample) -> (Vec4, Vec4) {
    (
        sample.translation,
        rotation::quaternion_euler_order4(sample.rotation),
    )
}

#[cfg(test)]
mod tests;
