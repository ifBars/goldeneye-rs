//! Class-four virtual +2c past its entry guards (80324860 -> 803346d0), as a
//! resumable per-node cursor. Each stage runs once, in source order; effects
//! already applied (record cache, frame decode, scope scratch locals, written
//! mask, shared 0xC000) stay applied when a later stage pauses or fails. Known
//! source NULL results return byte 0 at their exact point. Child +0x80, +0x84
//! and +0x6c are never read by this route.
mod live;
mod record;
mod source;
mod state;
use super::{NodeId, Store, pointee::ParameterPointer};
use crate::animation::{
    clip, context as skin_context,
    frame::{self, cache::Cache},
    scratch::evaluation::{NodeContext, Read, Step},
    skeleton::LocalPose,
};
use anyhow::{Context, Result, bail, ensure};
pub use live::LiveInputs;
use record::Lookup;
pub use source::{
    AnimationFacts, Budget, ClipSource, Residency, SkeletonView, SkinPair, SkinVectors,
};

const ONE: u32 = 0x3f80_0000;
const SAMPLED: u32 = 0xc000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Skeleton,
    Masks,
    Fade,
    Coordinate,
    Select,
    Wrapper,
    Pair,
    Descriptor,
    Facts,
    Request,
    Frame,
    Interpolation,
    Alternate,
    Consumer,
    SourceSkin,
    TargetSkin,
    Locals,
    Mask,
    Auxiliary,
    Flags,
    Secondary,
    Postprocess,
    Returned(u8),
}
/// A typed pause at the exact reached point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    AnimatorState,
    ChildState,
    Coordinate,
    Wrapper,
    Descriptor,
    Body,
    SourceSkin,
    TargetSkin,
    RecordForm,
    LodMask,
    Fade,
    TwoClip,
    FrameCount,
    Format,
    Auxiliary,
    FrameInterpolation,
    FrameAuxiliary,
    SkinAuxiliary,
    AlternateAnimation,
    AlternateConsumer,
    DifferentSkin,
    PartialMask,
    SecondaryClips,
    ComponentPostprocess,
}
/// Owner reads captured when the evaluator invokes the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeInputs {
    /// Animator+0x135.
    pub component_flags: Read<u8>,
    /// Slot +0x10..+0x1c.
    pub slot_masks: Read<[u32; 4]>,
    /// None: Animator+0x114 is NULL (source returns 0).
    pub skeleton: Option<SkeletonView>,
    /// Evaluator success count before this node (argument r7).
    pub prior_successes: u32,
}
/// Bounded, lane-free evidence of one node's sampler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace {
    pub selected_index: Option<usize>,
    pub fraction_bits: Option<u32>,
    pub key_reads: usize,
    pub record_cache_written: bool,
    pub generation: Option<u32>,
    pub animation: Option<(u32, u32)>,
    pub frame: Option<u32>,
    pub format_flags: Option<u32>,
    pub bone_mask: Option<[u32; 4]>,
    pub cache_hit: Option<bool>,
    pub decode_work: Option<(usize, usize, usize)>,
    pub rotations: usize,
    pub unverified_rotations: usize,
    pub animation_translations: usize,
    pub fallback_translations: usize,
    pub root_y_scale_bits: Option<u32>,
    pub locals_digest: Option<u64>,
    pub pending: Option<Boundary>,
}
#[derive(Debug, Clone)]
pub struct Cursor {
    scope: u64,
    node: NodeId,
    slot: u8,
    stage: Stage,
    trace: Trace,
    mask: Option<[u32; 4]>,
    fade: Option<u32>,
    coordinate: Option<u32>,
    selection: Option<clip::Selection>,
    resident: Option<(u32, super::position::Binding, u32)>,
    facts: Option<AnimationFacts>,
    source_pair: Option<SkinPair>,
    request: Option<clip::FrameRequest>,
    decoded: Option<frame::DecodedFrame>,
    source_skin: Option<SkinVectors>,
    target_skin: Option<SkinVectors>,
}
impl Cursor {
    /// Created after the entry guard returned its Sampling boundary.
    pub fn new(scope: u64, node: NodeId, slot: u8) -> Self {
        Self {
            scope,
            node,
            slot,
            stage: Stage::Skeleton,
            trace: Trace::default(),
            mask: None,
            fade: None,
            coordinate: None,
            selection: None,
            resident: None,
            facts: None,
            source_pair: None,
            request: None,
            decoded: None,
            source_skin: None,
            target_skin: None,
        }
    }
    pub fn scope(&self) -> u64 {
        self.scope
    }
    pub fn node(&self) -> NodeId {
        self.node
    }
    /// The evaluator slot whose list reached this node.
    pub fn slot(&self) -> u8 {
        self.slot
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn trace(&self) -> &Trace {
        &self.trace
    }
    pub fn returned(&self) -> Option<u8> {
        match self.stage {
            Stage::Returned(byte) => Some(byte),
            _ => None,
        }
    }
    fn pause(&mut self, boundary: Boundary) -> Result<Step<u8>> {
        self.trace.pending = Some(boundary);
        Ok(Step::Pending)
    }
    fn finish(&mut self, byte: u8) {
        self.stage = Stage::Returned(byte);
        // Large intermediates are not retained after the node returns.
        self.decoded = None;
        self.source_skin = None;
        self.target_skin = None;
    }
}
impl Store {
    /// Resumes one node's sampler from its retained cursor.
    pub fn sample(
        &mut self,
        cursor: &mut Cursor,
        inputs: NodeInputs,
        cx: &mut NodeContext<'_>,
        cache: &mut Cache,
        source: &mut impl ClipSource,
    ) -> Result<Step<u8>> {
        ensure!(
            cursor.scope == cx.ordinal(),
            "sampler cursor belongs to another evaluation scope"
        );
        if let Stage::Returned(byte) = cursor.stage {
            return Ok(Step::Done(byte));
        }
        cursor.trace.pending = None;
        let budget = source.budget();
        loop {
            let header = self
                .headers
                .get_mut(&cursor.node)
                .context("sampled script absent")?;
            match cursor.stage {
                Stage::Skeleton => {
                    if inputs.skeleton.is_none() {
                        cursor.finish(0);
                        continue;
                    }
                    cursor.stage = Stage::Masks;
                }
                Stage::Masks => {
                    let (Read::Known(flags), Read::Known(masks)) =
                        (inputs.component_flags, inputs.slot_masks)
                    else {
                        return cursor.pause(Boundary::AnimatorState);
                    };
                    if flags & 0x80 != 0 {
                        return cursor.pause(Boundary::LodMask);
                    }
                    cursor.mask = Some(masks);
                    cursor.stage = Stage::Fade;
                }
                Stage::Fade => {
                    if inputs.prior_successes != 0 {
                        return cursor.pause(Boundary::Fade);
                    }
                    cursor.fade = Some(ONE);
                    cursor.stage = Stage::Coordinate;
                }
                Stage::Coordinate => {
                    // The +0x60 pointee through its typed role, never a default.
                    let value = match header.parameter_pointer() {
                        ParameterPointer::ConstructorInlinePhase => header.word(0x64),
                        ParameterPointer::Null | ParameterPointer::Unknown => None,
                    };
                    let Some(value) = value else {
                        return cursor.pause(Boundary::Coordinate);
                    };
                    cursor.coordinate = Some(value);
                    cursor.stage = Stage::Select;
                }
                Stage::Select => {
                    let (Some(count), Some(flags)) = (header.byte(0x74), header.word(0x20)) else {
                        return cursor.pause(Boundary::ChildState);
                    };
                    let Read::Known(component) = inputs.component_flags else {
                        return cursor.pause(Boundary::AnimatorState);
                    };
                    // Keys are read only as the source reaches them (count one
                    // reads none); an unknown reached key pauses.
                    let header_ref = &*header;
                    let Some(selection) = clip::select_lazy(
                        usize::from(count),
                        |index| Ok(header_ref.clip_word(index, 0x14)),
                        clip::BlendInputs {
                            scalar_bits: cursor.coordinate.context("coordinate absent")?,
                            child_flags_raw: flags,
                            component_flags_raw: component,
                        },
                        clip::BlendConstants::source_initial(),
                        budget.keys,
                    )?
                    else {
                        return cursor.pause(Boundary::ChildState);
                    };
                    cursor.trace.selected_index = Some(selection.source_index);
                    cursor.trace.fraction_bits = Some(selection.fraction_bits);
                    cursor.trace.key_reads = selection.key_reads;
                    cursor.selection = Some(selection);
                    cursor.stage = Stage::Wrapper;
                }
                Stage::Wrapper => match source.wrapper(header.file())? {
                    Residency::Pending => return cursor.pause(Boundary::Wrapper),
                    Residency::Absent => cursor.finish(0),
                    Residency::Resident => cursor.stage = Stage::Pair,
                },
                Stage::Pair => {
                    if cursor
                        .selection
                        .context("selection absent")?
                        .second_index
                        .is_some()
                    {
                        return cursor.pause(Boundary::TwoClip);
                    }
                    cursor.stage = Stage::Descriptor;
                }
                Stage::Descriptor => {
                    let index = cursor.selection.context("selection absent")?.source_index;
                    let (lookup, written) = header.sample_record(index, source)?;
                    cursor.trace.record_cache_written |= written;
                    match lookup {
                        Lookup::Pending(boundary) => return cursor.pause(boundary),
                        Lookup::Absent => cursor.finish(0),
                        Lookup::Resident {
                            file,
                            binding,
                            generation,
                        } => {
                            cursor.trace.generation = Some(generation);
                            cursor.resident = Some((file, binding, generation));
                            cursor.stage = Stage::Facts;
                        }
                    }
                }
                Stage::Facts => {
                    let (file, binding, _) = cursor.resident.context("record absent")?;
                    let facts = source.animation(file, binding)?;
                    let view = inputs.skeleton.context("skeleton absent")?;
                    // 80324af4: descriptor skin reference or bound secondary.
                    let pair = match clip::skin_request(
                        u64::from(file),
                        facts.skin_reference,
                        view.secondary.map(|p| clip::SkinPair {
                            owner: u64::from(p.file),
                            reference: p.reference,
                        }),
                    )? {
                        clip::SkinRequest::BoundSecondary(p)
                        | clip::SkinRequest::DescriptorReference(p) => SkinPair {
                            file: u32::try_from(p.owner)?,
                            reference: p.reference,
                        },
                    };
                    let index = cursor.selection.context("selection absent")?.source_index;
                    let reference = header
                        .clip_word(index, 4)
                        .context("clip reference unknown")?;
                    cursor.trace.animation = Some((file, reference));
                    cursor.source_pair = Some(pair);
                    cursor.facts = Some(facts);
                    cursor.stage = Stage::Request;
                }
                Stage::Request => {
                    let index = cursor.selection.context("selection absent")?.source_index;
                    let facts = cursor.facts.context("facts absent")?;
                    let (Some(range), Some(position), Some(flags)) = (
                        header.clip_word(index, 0x18),
                        header.word(0x28),
                        header.word(0x20),
                    ) else {
                        return cursor.pause(Boundary::ChildState);
                    };
                    let child_format = if flags & 0x100 != 0 {
                        let (Some(high), Some(low)) = (header.byte(0x72), header.byte(0x73)) else {
                            return cursor.pause(Boundary::ChildState);
                        };
                        Some(u16::from_be_bytes([high, low]))
                    } else {
                        None
                    };
                    let Read::Known(component) = inputs.component_flags else {
                        return cursor.pause(Boundary::AnimatorState);
                    };
                    let request = clip::frame_request(
                        clip::FrameInputs {
                            start: (range >> 16) as i16,
                            end: range as i16,
                            animation_frames: facts.frames,
                            normalized_position_bits: position,
                            child_flags_raw: flags,
                            component_flags_raw: component,
                            animation_word10_raw: facts.word10,
                            child_format_raw: child_format,
                            bone_mask: cursor.mask.context("mask absent")?,
                            skin_bone_mask: None,
                        },
                        clip::FrameConstants::source_initial(),
                    )?;
                    cursor.trace.frame = Some(request.cache_frame0);
                    cursor.trace.format_flags = Some(request.format_flags_raw);
                    cursor.trace.bone_mask = Some(request.bone_mask);
                    cursor.request = Some(request);
                    cursor.stage = Stage::Frame;
                }
                Stage::Frame => {
                    let facts = cursor.facts.context("facts absent")?;
                    let request = cursor.request.context("request absent")?;
                    if !(1..=128).contains(&facts.frames) {
                        return cursor.pause(Boundary::FrameCount);
                    }
                    if facts.auxiliary_count != 0 {
                        return cursor.pause(Boundary::FrameAuxiliary);
                    }
                    if request.format_flags_raw != 0 {
                        return cursor.pause(Boundary::Format);
                    }
                    let (file, binding, generation) = cursor.resident.context("record absent")?;
                    let (_, animation) = cursor.trace.animation.context("animation absent")?;
                    let key = frame::cache::Key {
                        owner: cache.owner(),
                        file,
                        animation,
                        directory_index: binding.directory_index,
                        generation,
                    };
                    let payload = source.payload(file, binding)?;
                    let (decoded, hit) = cache.frame(
                        key,
                        facts.layout(),
                        request.cache_frame0,
                        request.cache_mask,
                        payload,
                        budget.frame,
                    )?;
                    cursor.trace.cache_hit = Some(hit);
                    cursor.trace.decode_work = Some((
                        decoded.work.scalar_records,
                        decoded.work.keys,
                        decoded.work.coefficients,
                    ));
                    cursor.decoded = Some(decoded);
                    cursor.stage = Stage::Interpolation;
                }
                Stage::Interpolation => {
                    // 80324cac: a second frame is fetched only after frame 0.
                    if cursor
                        .request
                        .context("request absent")?
                        .requested_frame1
                        .is_some()
                    {
                        return cursor.pause(Boundary::FrameInterpolation);
                    }
                    cursor.stage = Stage::Alternate;
                }
                Stage::Alternate => {
                    let facts = cursor.facts.context("facts absent")?;
                    let none = facts.partner_reference == u32::MAX
                        || (facts.partner_reference & 0xffff == u32::from(facts.self_index)
                            && facts.partner_wrapper == u32::MAX);
                    if !none {
                        return cursor.pause(Boundary::AlternateAnimation);
                    }
                    cursor.stage = Stage::Consumer;
                }
                Stage::Consumer => {
                    let flags = header.word(0x20).context("child flags unknown")?;
                    if flags & 0x1000 != 0 {
                        return cursor.pause(Boundary::AlternateConsumer);
                    }
                    cursor.stage = Stage::SourceSkin;
                }
                Stage::SourceSkin => {
                    let pair = cursor.source_pair.context("source skin absent")?;
                    match source.skin(pair)? {
                        Read::Unknown => return cursor.pause(Boundary::SourceSkin),
                        Read::Known(None) => cursor.finish(0),
                        Read::Known(Some(vectors)) => {
                            cursor.source_skin = Some(vectors);
                            cursor.stage = Stage::TargetSkin;
                        }
                    }
                }
                Stage::TargetSkin => {
                    let primary = inputs.skeleton.context("skeleton absent")?.primary;
                    match source.skin(primary)? {
                        Read::Unknown => return cursor.pause(Boundary::TargetSkin),
                        Read::Known(None) => cursor.finish(0),
                        Read::Known(Some(vectors)) => {
                            cursor.target_skin = Some(vectors);
                            cursor.stage = Stage::Locals;
                        }
                    }
                }
                Stage::Locals => {
                    if let Some(boundary) = Self::consumer_gate(cursor, &inputs)? {
                        return cursor.pause(boundary);
                    }
                    let flags = header.word(0x20).context("child flags unknown")?;
                    let locals = Self::prepare(cursor, flags, budget)?;
                    let view = inputs.skeleton.context("skeleton absent")?;
                    let mask = cursor.request.context("request absent")?.bone_mask;
                    let fade = cursor.fade.context("fade absent")?;
                    cx.scratch(view.bones, 0, budget.bones)?
                        .sample_script(&locals, mask, fade)?;
                    cursor.stage = Stage::Mask;
                }
                Stage::Mask => {
                    // 80334bf0: the consumer ORs its mask into 806426b0.
                    cx.or_written_mask(cursor.request.context("request absent")?.bone_mask)?;
                    cursor.decoded = None;
                    cursor.source_skin = None;
                    cursor.target_skin = None;
                    cursor.stage = Stage::Auxiliary;
                }
                Stage::Auxiliary => {
                    // 80334c34: body+0x80 auxiliary channels (80335350) are
                    // reached only after the locals and written mask.
                    if cursor.facts.context("facts absent")?.auxiliary_word != 0 {
                        return cursor.pause(Boundary::Auxiliary);
                    }
                    cursor.stage = Stage::Flags;
                }
                Stage::Flags => {
                    // 80324f30: the callback, not the consumer, sets 0xC000.
                    cx.or_flags(SAMPLED)?;
                    cursor.stage = Stage::Secondary;
                }
                Stage::Secondary => match header.byte(0x75) {
                    Some(0) => cursor.stage = Stage::Postprocess,
                    Some(_) => return cursor.pause(Boundary::SecondaryClips),
                    None => return cursor.pause(Boundary::ChildState),
                },
                Stage::Postprocess => {
                    let Read::Known(component) = inputs.component_flags else {
                        return cursor.pause(Boundary::AnimatorState);
                    };
                    if component & 0x08 != 0 {
                        return cursor.pause(Boundary::ComponentPostprocess);
                    }
                    cursor.finish(1);
                }
                Stage::Returned(byte) => return Ok(Step::Done(byte)),
            }
        }
    }
    /// Reached-only preconditions of the supported one-clip consumer.
    fn consumer_gate(cursor: &Cursor, inputs: &NodeInputs) -> Result<Option<Boundary>> {
        let source = cursor.source_skin.as_ref().context("source skin absent")?;
        let target = cursor.target_skin.as_ref().context("target skin absent")?;
        if source.key != target.key {
            return Ok(Some(Boundary::DifferentSkin));
        }
        if source.auxiliary_count != 0 || target.auxiliary_count != 0 {
            return Ok(Some(Boundary::SkinAuxiliary));
        }
        let mask = cursor.request.context("request absent")?.bone_mask;
        let bones = inputs.skeleton.context("skeleton absent")?.bones;
        // A skeleton wider than the 128-bit mask pauses instead of indexing past it.
        if !(0..bones).all(|i| mask.get(i / 32).is_some_and(|w| w & (1 << (i % 32)) != 0)) {
            return Ok(Some(Boundary::PartialMask));
        }
        Ok(None)
    }
    /// 803346d0 candidate: root bias once, packed versus fallback translations.
    fn prepare(cursor: &mut Cursor, child_flags: u32, budget: Budget) -> Result<Vec<LocalPose>> {
        let facts = cursor.facts.context("facts absent")?;
        let request = cursor.request.context("request absent")?;
        let decoded = cursor.decoded.as_ref().context("decoded frame absent")?;
        let source = cursor.source_skin.as_ref().context("source skin absent")?;
        let target = cursor.target_skin.as_ref().context("target skin absent")?;
        fn skin(s: &SkinVectors) -> skin_context::SkinTranslations<'_> {
            skin_context::SkinTranslations {
                key: s.key,
                vectors: &s.vectors,
                auxiliary_count: s.auxiliary_count,
            }
        }
        let candidate = skin_context::prepare(
            skin_context::Inputs {
                frame: decoded,
                source: skin(source),
                target: skin(target),
                translation_mask: facts.translation_mask,
                root_bias_bits: facts.root_bias_bits,
                format_flags_raw: request.format_flags_raw,
                frame_fraction_bits: request.frame_fraction_bits,
                consumer_flags_raw: child_flags,
            },
            skin_context::Budget {
                bones: budget.bones,
            },
        )?;
        let mut locals = Vec::new();
        locals.try_reserve_exact(candidate.locals.len())?;
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        for local in &candidate.locals {
            for word in local.translation_bits.iter().chain(&local.quaternion_bits) {
                for byte in word.to_be_bytes() {
                    digest = (digest ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
            locals.push(LocalPose {
                translation_bits: local.translation_bits,
                quaternion_bits: local.quaternion_bits,
            });
        }
        let trace = &mut cursor.trace;
        trace.rotations = candidate.locals.len();
        trace.unverified_rotations = candidate
            .locals
            .iter()
            .filter(|l| l.rotation_precision == frame::Precision::HostSqrtUnverified)
            .count();
        trace.animation_translations = candidate.animation_translations;
        trace.fallback_translations = candidate.fallback_translations;
        trace.root_y_scale_bits = Some(candidate.root_y_scale_bits);
        trace.locals_digest = Some(digest);
        if locals.is_empty() {
            bail!("sampled candidate has no locals");
        }
        Ok(locals)
    }
}

#[cfg(test)]
#[path = "tests/fixtures.rs"]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
