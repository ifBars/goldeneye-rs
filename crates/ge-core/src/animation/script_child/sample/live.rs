//! Class-four virtual +2c for the live animator: the same record cache, clip
//! request, decode and skin preparation as the resumable cursor, plus the
//! transition fade, the adjacent-frame interpolation and partial bone masks
//! that a running animator reaches. Unreconstructed branches are reported.
use super::{AnimationFacts, ClipSource, Residency, SkeletonView, SkinPair, SkinVectors, record};
use crate::animation::{
    clip, composition, context as skin_context, frame,
    live::{NodePose, Unreconstructed},
    rotation::interpolate,
    scratch::evaluation::Read,
    script_child::{Header, NodeId, Store, evaluation},
    skeleton::LocalPose,
};
use anyhow::{Context, Result, ensure};

/// Animator reads the evaluator passes to the node.
#[derive(Debug, Clone, Copy)]
pub struct LiveInputs {
    pub skeleton: SkeletonView,
    /// Animator +0x135.
    pub component_flags: u8,
    /// Animator +0x20.
    pub animator_reference: u32,
    /// Slot +0x10..+0x1c.
    pub slot_mask: [u32; 4],
    /// Earlier nodes of this slot that returned success.
    pub successes: u32,
}

fn bit(mask: [u32; 4], bone: usize) -> bool {
    mask[bone / 32] & (1 << (bone % 32)) != 0
}

fn skin(vectors: &SkinVectors) -> skin_context::SkinTranslations<'_> {
    skin_context::SkinTranslations {
        key: vectors.key,
        vectors: &vectors.vectors,
        auxiliary_count: vectors.auxiliary_count,
    }
}

fn all_bones(count: u8) -> [u32; 4] {
    let mut mask = [0; 4];
    for bone in 0..usize::from(count.min(128)) {
        mask[bone / 32] |= 1 << (bone % 32);
    }
    mask
}

/// The script state every selected clip is sampled with.
#[derive(Debug, Clone, Copy)]
struct ClipRequest {
    flags: u32,
    component_flags: u8,
    slot_mask: [u32; 4],
    view: SkeletonView,
}

/// Rotation by the source interpolation, translation by its fused
/// `(b - a) * t + a`.
fn blend(from: LocalPose, to: LocalPose, weight: f32) -> LocalPose {
    let rotation = interpolate(
        from.quaternion_bits.map(f32::from_bits),
        to.quaternion_bits.map(f32::from_bits),
        weight,
    );
    let start = from.translation_bits.map(f32::from_bits);
    let end = to.translation_bits.map(f32::from_bits);
    let translation: [f32; 4] =
        std::array::from_fn(|lane| (end[lane] - start[lane]).mul_add(weight, start[lane]));
    LocalPose {
        translation_bits: translation.map(f32::to_bits),
        quaternion_bits: rotation.map(f32::to_bits),
    }
}

/// One selected clip of the current script frame: its locals and bone mask,
/// or `None` where the source returns without writing.
fn clip_locals(
    header: &mut Header,
    index: usize,
    request: ClipRequest,
    source: &mut impl ClipSource,
) -> Result<Option<(Vec<LocalPose>, [u32; 4])>> {
    let ClipRequest {
        flags,
        component_flags,
        slot_mask,
        view,
    } = request;
    let budget = source.budget();
    let (file, binding) = match header.sample_record(index, source)?.0 {
        record::Lookup::Resident { file, binding, .. } => (file, binding),
        record::Lookup::Absent => return Ok(None),
        record::Lookup::Pending(_) => return Err(Unreconstructed("pending clip body").into()),
    };
    let facts: AnimationFacts = source.animation(file, binding)?;
    let pair = match clip::skin_request(
        u64::from(file),
        facts.skin_reference,
        view.secondary.map(|p| clip::SkinPair {
            owner: u64::from(p.file),
            reference: p.reference,
        }),
    )? {
        clip::SkinRequest::BoundSecondary(p) | clip::SkinRequest::DescriptorReference(p) => {
            SkinPair {
                file: u32::try_from(p.owner)?,
                reference: p.reference,
            }
        }
    };
    let range = header
        .clip_word(index, 0x18)
        .context("clip range unknown")?;
    let position = header.word(0x28).context("clip position unknown")?;
    let child_format = if flags & 0x100 != 0 {
        let (Some(high), Some(low)) = (header.byte(0x72), header.byte(0x73)) else {
            anyhow::bail!("script frame format unknown");
        };
        Some(u16::from_be_bytes([high, low]))
    } else {
        None
    };
    let frame_request = clip::frame_request(
        clip::FrameInputs {
            start: (range >> 16) as i16,
            end: range as i16,
            animation_frames: facts.frames,
            normalized_position_bits: position,
            child_flags_raw: flags,
            component_flags_raw: component_flags,
            animation_word10_raw: facts.word10,
            child_format_raw: child_format,
            bone_mask: slot_mask,
            skin_bone_mask: None,
        },
        clip::FrameConstants::source_initial(),
    )?;
    ensure!(
        (1..=128).contains(&facts.frames),
        Unreconstructed("frame count beyond the direct decoder")
    );
    ensure!(
        facts.auxiliary_count == 0 && facts.auxiliary_word == 0,
        Unreconstructed("auxiliary animation channels")
    );
    ensure!(
        frame_request.format_flags_raw == 0 && flags & 0x1000 == 0,
        Unreconstructed("alternate animation consumer")
    );
    ensure!(
        facts.partner_reference == u32::MAX
            || (facts.partner_reference & 0xffff == u32::from(facts.self_index)
                && facts.partner_wrapper == u32::MAX),
        Unreconstructed("partner animation")
    );
    let Read::Known(source_skin) = source.skin(pair)? else {
        return Err(Unreconstructed("source skin").into());
    };
    let Some(source_skin) = source_skin else {
        return Ok(None);
    };
    let Read::Known(target_skin) = source.skin(view.primary)? else {
        return Err(Unreconstructed("target skin").into());
    };
    let Some(target_skin) = target_skin else {
        return Ok(None);
    };
    ensure!(
        source_skin.key == target_skin.key
            && source_skin.auxiliary_count == 0
            && target_skin.auxiliary_count == 0
            && target_skin.vectors.len() == view.bones,
        Unreconstructed("skin retargeting")
    );
    let layout = facts.layout();
    let mut prepared = |frame_index: u32| -> Result<Vec<skin_context::Local>> {
        let decoded = frame::decode(
            source.payload(file, binding)?,
            layout,
            frame_index,
            all_bones(layout.rotation_count),
            budget.frame,
        )?;
        Ok(skin_context::prepare(
            skin_context::Inputs {
                frame: &decoded,
                source: skin(&source_skin),
                target: skin(&target_skin),
                translation_mask: facts.translation_mask,
                root_bias_bits: facts.root_bias_bits,
                format_flags_raw: 0,
                frame_fraction_bits: 0,
                consumer_flags_raw: flags,
            },
            skin_context::Budget {
                bones: budget.bones,
            },
        )?
        .locals)
    };
    let fraction = f32::from_bits(frame_request.frame_fraction_bits);
    let first = prepared(frame_request.cache_frame0)?;
    let second = match frame_request.cache_frame1 {
        Some(next) if fraction != 0.0 => Some(prepared(next)?),
        _ => None,
    };
    let mask = frame_request.bone_mask;
    let mut locals = Vec::new();
    locals.try_reserve_exact(first.len())?;
    for (bone, local) in first.iter().enumerate() {
        let mut translation = local.translation_bits.map(f32::from_bits);
        let mut rotation = local.quaternion_bits.map(f32::from_bits);
        if !bit(mask, bone) {
            translation = target_skin.vectors[bone].map(f32::from_bits);
        } else if let Some(next) = second.as_ref().map(|frames| &frames[bone]) {
            rotation = interpolate(rotation, next.quaternion_bits.map(f32::from_bits), fraction);
            if bit(facts.translation_mask, bone) {
                let to = next.translation_bits.map(f32::from_bits);
                translation = std::array::from_fn(|lane| {
                    (to[lane] - translation[lane]).mul_add(fraction, translation[lane])
                });
            }
        }
        locals.push(LocalPose {
            translation_bits: translation.map(f32::to_bits),
            quaternion_bits: rotation.map(f32::to_bits),
        });
    }
    Ok(Some((locals, mask)))
}

impl Store {
    pub fn evaluate_live(
        &mut self,
        id: NodeId,
        inputs: LiveInputs,
        source: &mut impl ClipSource,
    ) -> Result<NodePose> {
        match self
            .evaluate_guard(id, || Ok(Some(inputs.animator_reference)))?
            .outcome
        {
            evaluation::Outcome::Returned(0) => return Ok(NodePose::Skipped),
            evaluation::Outcome::Pending(evaluation::Boundary::Sampling) => {}
            _ => return Err(Unreconstructed("script entry guard").into()),
        }
        let header = self
            .headers
            .get_mut(&id)
            .context("evaluated script absent")?;
        ensure!(
            inputs.component_flags & 0x80 == 0,
            Unreconstructed("LOD bone mask")
        );
        // 80321020: the first successful node of a slot is not faded.
        let fade = if inputs.successes == 0 {
            1.0
        } else {
            f32::from_bits(composition::fade(
                header.word(0x34).context("transition scalar unknown")?,
                header.word(0x24).context("transition curve unknown")?,
                composition::CurveConstants::source_initial(),
            )?)
        };
        let (Some(count), Some(flags)) = (header.byte(0x74), header.word(0x20)) else {
            anyhow::bail!("script clip state unknown");
        };
        let coordinate = header.word(0x64).context("script coordinate unknown")?;
        let header_ref = &*header;
        let budget = source.budget();
        let selection = clip::select_lazy(
            usize::from(count),
            |index| Ok(header_ref.clip_word(index, 0x14)),
            clip::BlendInputs {
                scalar_bits: coordinate,
                child_flags_raw: flags,
                component_flags_raw: inputs.component_flags,
            },
            clip::BlendConstants::source_initial(),
            budget.keys,
        )?
        .context("script clip thresholds unknown")?;
        match source.wrapper(header.file())? {
            Residency::Resident => {}
            Residency::Absent => return Ok(NodePose::Skipped),
            Residency::Pending => return Err(Unreconstructed("pending script wrapper").into()),
        }
        let request = ClipRequest {
            flags,
            component_flags: inputs.component_flags,
            slot_mask: inputs.slot_mask,
            view: inputs.skeleton,
        };
        let Some((mut locals, mask)) =
            clip_locals(header, selection.source_index, request, source)?
        else {
            return Ok(NodePose::Skipped);
        };
        // 0x80335860: two clips blend bone by bone by the selection fraction
        // before the transition fade. Both sides carry the target skin's
        // translation for the bones their clip does not translate.
        if let Some(index) = selection.second_index {
            let Some((second, _)) = clip_locals(header, index, request, source)? else {
                return Ok(NodePose::Skipped);
            };
            ensure!(
                second.len() == locals.len(),
                Unreconstructed("two-clip blend across skeletons")
            );
            let weight = f32::from_bits(selection.fraction_bits);
            for (local, next) in locals.iter_mut().zip(second) {
                *local = blend(*local, next, weight);
            }
        }
        ensure!(
            header.byte(0x75) == Some(0),
            Unreconstructed("secondary clips")
        );
        ensure!(
            inputs.component_flags & 0x08 == 0,
            Unreconstructed("component postprocess")
        );
        Ok(NodePose::Script { locals, mask, fade })
    }
}
