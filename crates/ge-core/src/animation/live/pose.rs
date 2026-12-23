//! `80306d70`: walk each active slot from its oldest node to its newest into a
//! layer buffer, blend later layers over the first one by the slot weight, and
//! report a commit only when a script node set the commit flag.
use super::Unreconstructed;
use crate::animation::{
    layers::NodeId, rotation::interpolate, scratch::evaluation::WEIGHT_EPSILON_BITS,
    skeleton::LocalPose,
};
use anyhow::{Result, ensure};

/// Slot flag bit 1: blend only the bones the layer wrote.
const MASKED_BLEND: u16 = 2;

/// One physical slot as the evaluator reads it.
#[derive(Debug, Clone, Copy)]
pub struct SlotState<'a> {
    pub weight_bits: u32,
    pub flags: u16,
    pub mask: [u32; 4],
    /// Newest first, as the source list links them.
    pub nodes: &'a [NodeId],
}

/// What one node's virtual +2c put into the layer buffer.
#[derive(Debug, Clone, PartialEq)]
pub enum NodePose {
    /// The node returned zero and wrote nothing.
    Skipped,
    /// A class-four sample. `locals` holds every bone; bones outside `mask`
    /// carry the fallback translation and their rotation is not read.
    /// `fade` below one blends toward what earlier nodes left in the layer.
    Script {
        locals: Vec<LocalPose>,
        mask: [u32; 4],
        fade: f32,
    },
    /// A snapshot control copies its captured locals over the whole layer.
    Captured(Vec<LocalPose>),
}

const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

fn bit(mask: [u32; 4], bone: usize) -> bool {
    mask[bone / 32] & (1 << (bone % 32)) != 0
}
fn floats(bits: [u32; 4]) -> [f32; 4] {
    bits.map(f32::from_bits)
}
/// The source's paired `(b - a) * t + a` with a fused multiply-add.
fn lerp(from: [f32; 4], to: [f32; 4], weight: f32) -> [f32; 4] {
    std::array::from_fn(|lane| (to[lane] - from[lane]).mul_add(weight, from[lane]))
}

struct Layer {
    bones: Vec<Option<LocalPose>>,
    written: [u32; 4],
}
impl Layer {
    fn new(bones: usize) -> Self {
        Self {
            bones: vec![None; bones],
            written: [0; 4],
        }
    }
    fn sample(&mut self, locals: &[LocalPose], mask: [u32; 4], fade: f32) -> Result<()> {
        ensure!(
            locals.len() == self.bones.len(),
            "sampled bone count differs from the skeleton"
        );
        let inverse = 1.0 - fade;
        for (index, (slot, new)) in self.bones.iter_mut().zip(locals).enumerate() {
            let existing = *slot;
            let mut translation = floats(new.translation_bits);
            let rotation = if bit(mask, index) {
                let sampled = floats(new.quaternion_bits);
                if inverse != 0.0 {
                    let old = existing.ok_or(Unreconstructed("fade over an unwritten bone"))?;
                    interpolate(sampled, floats(old.quaternion_bits), inverse)
                } else {
                    sampled
                }
            } else {
                IDENTITY
            };
            if inverse != 0.0 {
                let old = existing.ok_or(Unreconstructed("fade over an unwritten bone"))?;
                translation = lerp(translation, floats(old.translation_bits), inverse);
            }
            *slot = Some(LocalPose {
                translation_bits: translation.map(f32::to_bits),
                quaternion_bits: rotation.map(f32::to_bits),
            });
        }
        for (written, new) in self.written.iter_mut().zip(mask) {
            *written |= new;
        }
        Ok(())
    }
    fn capture(&mut self, locals: &[LocalPose]) -> Result<()> {
        ensure!(
            locals.len() == self.bones.len(),
            "captured bone count differs from the skeleton"
        );
        for (slot, local) in self.bones.iter_mut().zip(locals) {
            *slot = Some(*local);
        }
        self.written = [u32::MAX; 4];
        Ok(())
    }
}

/// `80306f20`: blend `current` into `accumulated` by the slot weight.
fn blend(accumulated: &mut Layer, current: &Layer, weight: f32, flags: u16) -> Result<()> {
    if current.written == [0; 4] {
        return Ok(());
    }
    let masked = flags & MASKED_BLEND != 0;
    for (index, (base, over)) in accumulated.bones.iter_mut().zip(&current.bones).enumerate() {
        if masked && !bit(current.written, index) {
            continue;
        }
        // Without the masked blend the source reads layer memory it never
        // wrote, which has no reconstructed value.
        let over = over.ok_or(Unreconstructed("layer blend over unwritten bones"))?;
        let old = base.ok_or(Unreconstructed("layer blend into unwritten bones"))?;
        *base = Some(LocalPose {
            translation_bits: lerp(
                floats(old.translation_bits),
                floats(over.translation_bits),
                weight,
            )
            .map(f32::to_bits),
            quaternion_bits: interpolate(
                floats(old.quaternion_bits),
                floats(over.quaternion_bits),
                weight,
            )
            .map(f32::to_bits),
        });
    }
    Ok(())
}

/// `80306d70` over the active slots. `node` receives the node, its slot's bone
/// mask and how many earlier nodes of the slot succeeded. Returns the locals to
/// commit, or `None` when no script node set the commit flag.
pub fn compose(
    bones: usize,
    slots: &[SlotState<'_>],
    mut node: impl FnMut(NodeId, [u32; 4], u32) -> Result<NodePose>,
) -> Result<Option<Vec<LocalPose>>> {
    ensure!(bones > 0 && bones <= 128, "unsupported animator bone count");
    let mut accumulated = Layer::new(bones);
    let mut layers = 0u32;
    let mut commit = false;
    for slot in slots {
        let weight = f32::from_bits(slot.weight_bits);
        // Ordered less-than: a NaN weight still evaluates.
        if weight < f32::from_bits(WEIGHT_EPSILON_BITS) || slot.nodes.is_empty() {
            continue;
        }
        let mut current = (layers != 0).then(|| Layer::new(bones));
        let layer = current.as_mut().unwrap_or(&mut accumulated);
        let mut successes = 0u32;
        let mut scripted = false;
        for &id in slot.nodes.iter().rev() {
            match node(id, slot.mask, successes)? {
                NodePose::Skipped => continue,
                NodePose::Script { locals, mask, fade } => {
                    layer.sample(&locals, mask, fade)?;
                    scripted = true;
                }
                NodePose::Captured(locals) => layer.capture(&locals)?,
            }
            successes += 1;
        }
        commit |= scripted;
        if let Some(current) = &current
            && scripted
        {
            blend(&mut accumulated, current, weight, slot.flags)?;
        }
        layers += 1;
    }
    if !commit {
        return Ok(None);
    }
    accumulated
        .bones
        .into_iter()
        .map(|bone| bone.ok_or_else(|| Unreconstructed("committed bone was never written").into()))
        .collect::<Result<Vec<_>>>()
        .map(Some)
}
