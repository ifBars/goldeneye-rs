use super::fixtures::{ANIMATION_FILE, Clips, SKIN, make_resident, store_byte, store_word};
use super::*;
use crate::animation::{
    composition,
    frame::cache::Cache,
    nodes::{Ids, OwnerId},
    scratch::{
        Arena, Context as Scratch,
        evaluation::{Evaluation, Layers, Progress, Stage as EvaluationStage, Tail},
    },
    script_child::evaluation::{Boundary as GuardBoundary, Outcome},
    skeleton::{self, BoneInput, Skeleton},
};
use std::sync::Arc;

const ANIMATION: u32 = 0x8300_0019;

// Authored synthetic owner over one actual script store and skeleton.
struct Rig {
    store: Store,
    node: NodeId,
    cursors: Vec<Cursor>,
    cache: Cache,
    clips: Clips,
    skeleton: Skeleton,
    component_flags: Read<u8>,
    foreign_cursor: bool,
}
impl Rig {
    fn new(keys: &[u32]) -> Self {
        let owner = OwnerId::new(3).unwrap();
        let mut store = Store::from_constructor(owner, 4);
        let mut ids = Ids::from_constructor(owner, 4);
        let node = store
            .allocate(&mut ids, ANIMATION_FILE, 0x8400_0002)
            .unwrap();
        store.bind_factory_context(node, 0, 3).unwrap();
        make_resident(&mut store, node, keys, ANIMATION);
        let bones = [
            BoneInput {
                parent: u16::MAX,
                range_end: 2,
                auxiliary_raw: [0; 2],
            },
            BoneInput {
                parent: 0,
                range_end: 2,
                auxiliary_raw: [0; 2],
            },
        ];
        Self {
            store,
            node,
            cursors: Vec::new(),
            cache: Cache::from_constructor(11, 8).unwrap(),
            clips: Clips::resident(2, 0.25),
            skeleton: Skeleton::initialize(
                &bones,
                skeleton::Budget {
                    bones: 8,
                    parent_visits: 8,
                },
            )
            .unwrap(),
            component_flags: Read::Known(0),
            foreign_cursor: false,
        }
    }
    fn view(&self) -> SkeletonView {
        SkeletonView {
            primary: SKIN,
            secondary: Some(SKIN),
            bones: self.skeleton.bones().len(),
            auxiliary_words: 0,
        }
    }
}
impl Layers for Rig {
    fn skeleton_present(&mut self) -> Result<bool> {
        Ok(true)
    }
    fn active_count(&mut self) -> Result<Read<u8>> {
        Ok(Read::Known(1))
    }
    fn weight_bits(&mut self, _: u8) -> Result<Read<u32>> {
        Ok(Read::Known(ONE))
    }
    fn tail(&mut self, _: u8) -> Result<Read<Tail>> {
        Ok(Read::Known(Tail::Node(self.node)))
    }
    fn prepare(&mut self, _: u8) -> Result<Step<()>> {
        Ok(Step::Done(()))
    }
    fn invoke(
        &mut self,
        node: NodeId,
        slot: u8,
        successes: u32,
        cx: &mut NodeContext<'_>,
    ) -> Result<Step<u8>> {
        let scope = if self.foreign_cursor {
            cx.ordinal() + 1
        } else {
            cx.ordinal()
        };
        let index = match self
            .cursors
            .iter()
            .position(|c| c.scope() == scope && c.node() == node && c.returned().is_none())
        {
            Some(index) => index,
            None => {
                let trace = self.store.evaluate_guard(node, || Ok(Some(0x8400_0002)))?;
                match trace.outcome {
                    Outcome::Returned(byte) => return Ok(Step::Done(byte)),
                    Outcome::Pending(GuardBoundary::Sampling) => {}
                    Outcome::Pending(_) => return Ok(Step::Pending),
                }
                self.cursors.push(Cursor::new(scope, node, slot));
                self.cursors.len() - 1
            }
        };
        let inputs = NodeInputs {
            component_flags: self.component_flags,
            slot_masks: Read::Known([u32::MAX; 4]),
            skeleton: Some(self.view()),
            prior_successes: successes,
        };
        self.store.sample(
            &mut self.cursors[index],
            inputs,
            cx,
            &mut self.cache,
            &mut self.clips,
        )
    }
    fn previous(&mut self, _: NodeId) -> Result<Read<Option<NodeId>>> {
        Ok(Read::Known(None))
    }
    fn commit(&mut self, scratch: &composition::Scratch) -> Result<Step<()>> {
        let bones = self.skeleton.bones().len();
        anyhow::ensure!(scratch.commit(&mut self.skeleton, None, bones)?);
        Ok(Step::Done(()))
    }
}
fn shared() -> (Scratch, Arena) {
    (Scratch::default(), Arena::from_constructor(21).unwrap())
}
fn run(rig: &mut Rig) -> (Scratch, Arena, Evaluation, Result<Progress>) {
    let (mut context, mut arena) = shared();
    let mut evaluation = Evaluation::begin(&mut context, &mut arena, rig, 4).unwrap();
    let progress = evaluation.advance(&mut context, &mut arena, rig);
    (context, arena, evaluation, progress)
}
fn locals(rig: &Rig) -> Vec<([u32; 4], [u32; 4])> {
    rig.skeleton
        .bones()
        .iter()
        .map(|b| (b.local_translation_bits(), b.local_quaternion_bits()))
        .collect()
}

#[test]
fn resident_one_clip_sample_commits_real_locals_through_the_scope() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    let (context, arena, evaluation, progress) = run(&mut rig);
    assert_eq!(progress.unwrap(), Progress::Returned);
    assert!(evaluation.committed() && evaluation.released());
    assert_eq!(evaluation.successful_samples(), 1);
    assert_eq!(context.flags(), Some(0x4000));
    assert_eq!(context.masks()[0], [Some(u32::MAX); 4]);
    assert_eq!(arena.live_reservations(), 0);
    // Committed locals: packed root T + bias 0.5, bone1 from skin fallback.
    let committed = locals(&rig);
    let quarter = 0.25f32.to_bits();
    assert_eq!(committed[0].0, [0.75f32.to_bits(), quarter, quarter, ONE]);
    assert_eq!(committed[1].0, rig.clips.vectors.vectors[1]);
    assert_eq!(committed[0].1[..3], [quarter; 3]);
    // Source order of provider reads, each once.
    assert_eq!(
        rig.clips.log,
        [
            "wrapper",
            "generation",
            "resolve",
            "body",
            "animation",
            "payload",
            "skin",
            "skin"
        ]
    );
    let trace = rig.cursors[0].trace();
    assert_eq!(
        (trace.selected_index, trace.fraction_bits),
        (Some(0), Some(0))
    );
    assert!(trace.record_cache_written);
    assert_eq!(trace.cache_hit, Some(false));
    assert_eq!((trace.rotations, trace.unverified_rotations), (2, 2));
    assert_eq!(
        (trace.animation_translations, trace.fallback_translations),
        (1, 1)
    );
    assert!(trace.locals_digest.is_some());
    // The record cache write is real header state.
    let header = rig.store.get(rig.node).unwrap();
    assert_eq!(header.clip_word(0, 8), Some(5));
    assert_eq!(header.clip_word(1, 8), Some(u32::MAX));
}

#[test]
fn deferred_phase_and_poisoned_unread_fields_do_not_change_the_sample() {
    let mut baseline = Rig::new(&[0, 0x3f00_0000]);
    run(&mut baseline).3.unwrap();
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    let token = Arc::new(());
    let capture = super::super::phase::ScalarCapture::new(9, Arc::downgrade(&token), 1, 0, None);
    rig.store
        .assign_phase_clamp(
            rig.node,
            super::super::phase::OrderedUpperClamp::new(capture, 0),
        )
        .unwrap();
    assert!(rig.store.get(rig.node).unwrap().phase_bits().is_err());
    store_word(&mut rig.store, rig.node, 0x84, None);
    store_byte(&mut rig.store, rig.node, 0x6c, None);
    store_byte(&mut rig.store, rig.node, 0x6d, None);
    let (_, _, evaluation, progress) = run(&mut rig);
    assert_eq!(progress.unwrap(), Progress::Returned);
    assert!(evaluation.committed());
    assert_eq!(locals(&rig), locals(&baseline));
    assert_eq!(rig.cursors[0].trace(), baseline.cursors[0].trace());
}

#[test]
fn coordinate_half_selects_record_one_and_writes_only_its_cache() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    store_word(&mut rig.store, rig.node, 0x64, Some(0x3f00_0000));
    run(&mut rig).3.unwrap();
    let trace = rig.cursors[0].trace();
    assert_eq!(
        (trace.selected_index, trace.fraction_bits),
        (Some(1), Some(0))
    );
    let header = rig.store.get(rig.node).unwrap();
    assert_eq!(header.clip_word(1, 8), Some(5));
    assert_eq!(header.clip_word(0, 8), Some(u32::MAX));
    // An unknown coordinate pauses before any provider call.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    store_word(&mut rig.store, rig.node, 0x64, None);
    let (_, _, evaluation, progress) = run(&mut rig);
    assert_eq!(
        progress.unwrap(),
        Progress::Pending(crate::animation::scratch::evaluation::Boundary::Node)
    );
    assert_eq!(rig.cursors[0].trace().pending, Some(Boundary::Coordinate));
    assert!(rig.clips.log.is_empty() && evaluation.pose().is_none());
}

#[test]
fn late_secondary_pause_keeps_the_sample_prefix_and_resume_repeats_nothing() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    store_byte(&mut rig.store, rig.node, 0x75, Some(1));
    let (mut context, mut arena) = shared();
    let mut evaluation = Evaluation::begin(&mut context, &mut arena, &mut rig, 4).unwrap();
    evaluation
        .advance(&mut context, &mut arena, &mut rig)
        .unwrap();
    assert_eq!(
        rig.cursors[0].trace().pending,
        Some(Boundary::SecondaryClips)
    );
    assert_eq!(rig.cursors[0].stage(), Stage::Secondary);
    // Locals, written mask and 0xC000 were applied at their source points.
    assert_eq!(context.flags(), Some(0xc000));
    assert_eq!(context.masks()[0], [Some(u32::MAX); 4]);
    assert_eq!(evaluation.pose().unwrap().successful_samples(), 1);
    assert_eq!(evaluation.successful_samples(), 0);
    let reads = rig.clips.log.len();
    // Authored resolution of the secondary count; resume finishes without
    // re-resolving, re-decoding or re-ORing anything.
    store_byte(&mut rig.store, rig.node, 0x75, Some(0));
    assert_eq!(
        evaluation
            .advance(&mut context, &mut arena, &mut rig)
            .unwrap(),
        Progress::Returned
    );
    assert_eq!(rig.clips.log.len(), reads);
    assert_eq!(rig.cache.decodes(), 1);
    assert!(evaluation.committed());
    assert_eq!(evaluation.successful_samples(), 1);
}

#[test]
fn provider_error_after_decode_latches_and_abort_drops_only_the_scope_scratch() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.clips.fail = Some("skin");
    let (mut context, mut arena) = shared();
    let mut evaluation = Evaluation::begin(&mut context, &mut arena, &mut rig, 4).unwrap();
    assert!(
        evaluation
            .advance(&mut context, &mut arena, &mut rig)
            .is_err()
    );
    assert_eq!(evaluation.stage(), EvaluationStage::Failed);
    assert_eq!(rig.cursors[0].stage(), Stage::SourceSkin);
    assert_eq!(rig.cache.decodes(), 1);
    assert_eq!(rig.store.get(rig.node).unwrap().clip_word(0, 8), Some(5));
    assert!(evaluation.pose().is_none());
    assert_eq!(context.flags(), Some(0));
    evaluation.abort(&mut context, &mut arena).unwrap();
    assert_eq!(arena.live_reservations(), 0);
}

#[test]
fn max_guard_and_null_results_return_zero_without_later_providers_or_scratch() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    {
        // Constructor-style sentinel in record 0's reference.
        let header = rig.store.headers.get_mut(&rig.node).unwrap();
        header.clip_write(0, 4, &u32::MAX.to_be_bytes()).unwrap();
    }
    let (context, _, evaluation, progress) = run(&mut rig);
    assert_eq!(progress.unwrap(), Progress::Returned);
    assert!(rig.clips.log.is_empty() && rig.cursors.is_empty());
    assert!(!evaluation.committed() && evaluation.pose().is_none());
    assert_eq!(context.flags(), Some(0));

    // Known NULL descriptor: the record cache write happens, then byte 0.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.clips.binding = None;
    let (context, _, evaluation, progress) = run(&mut rig);
    assert_eq!(progress.unwrap(), Progress::Returned);
    assert_eq!(rig.clips.log, ["wrapper", "generation", "resolve"]);
    assert_eq!(rig.cursors[0].returned(), Some(0));
    assert!(rig.cursors[0].trace().record_cache_written);
    assert!(!evaluation.committed() && evaluation.successful_samples() == 0);
    assert_eq!(context.flags(), Some(0));

    // Known NULL wrapper data returns before the record lookup.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.clips.wrapper = Residency::Absent;
    run(&mut rig).3.unwrap();
    assert_eq!(rig.clips.log, ["wrapper"]);
}

#[test]
fn reached_unsupported_branches_pause_at_their_exact_boundary() {
    // Nonzero format: after the descriptor, before any decode.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.clips.facts.word10 = 0x0200_0000;
    run(&mut rig).3.unwrap();
    assert_eq!(rig.cursors[0].trace().pending, Some(Boundary::Format));
    assert_eq!(rig.cache.decodes(), 0);
    // Adjacent frame: after frame 0 decoded.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    store_word(&mut rig.store, rig.node, 0x28, Some(0x3e00_0000));
    run(&mut rig).3.unwrap();
    assert_eq!(
        rig.cursors[0].trace().pending,
        Some(Boundary::FrameInterpolation)
    );
    assert_eq!(rig.cache.decodes(), 1);
    // Two-clip pair: after the wrapper, before the descriptor.
    let mut rig = Rig::new(&[0, 0x3f80_0000]);
    store_word(&mut rig.store, rig.node, 0x64, Some(0x3f00_0000));
    run(&mut rig).3.unwrap();
    assert_eq!(rig.cursors[0].trace().pending, Some(Boundary::TwoClip));
    assert_eq!(rig.clips.log, ["wrapper"]);
    // Component postprocess bit: after flags were applied.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.component_flags = Read::Known(0x08);
    let (context, ..) = run(&mut rig);
    assert_eq!(
        rig.cursors[0].trace().pending,
        Some(Boundary::ComponentPostprocess)
    );
    assert_eq!(context.flags(), Some(0xc000));
    // A real partner animation.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.clips.facts.partner_reference = 0x8300_0001;
    run(&mut rig).3.unwrap();
    assert_eq!(
        rig.cursors[0].trace().pending,
        Some(Boundary::AlternateAnimation)
    );
}

#[test]
fn frame_cache_is_reused_by_a_later_scope_and_foreign_cursor_scope_is_rejected() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    run(&mut rig).3.unwrap();
    // A fresh header state for a second evaluation over the same resident clip.
    let mut second = Rig::new(&[0, 0x3f00_0000]);
    second.cache = std::mem::replace(&mut rig.cache, Cache::from_constructor(11, 8).unwrap());
    run(&mut second).3.unwrap();
    assert_eq!(second.cursors[0].trace().cache_hit, Some(true));
    assert_eq!(locals(&second), locals(&rig));
    let mut foreign = Rig::new(&[0, 0x3f00_0000]);
    foreign.foreign_cursor = true;
    let (_, _, evaluation, progress) = run(&mut foreign);
    assert!(progress.is_err());
    assert_eq!(evaluation.stage(), EvaluationStage::Failed);
    assert!(foreign.clips.log.is_empty());
}

#[test]
fn selector_reads_only_reached_keys_and_an_unknown_reached_key_pauses() {
    // Count one reads no key at all: an unknown key cannot block record 0.
    let mut rig = Rig::new(&[0]);
    unknown_key(&mut rig, 0);
    run(&mut rig).3.unwrap();
    assert_eq!(rig.cursors[0].trace().key_reads, 0);
    assert_eq!(rig.cursors[0].trace().selected_index, Some(0));
    // Two records: key 0 is reached and known, key 1 is reached and unknown.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    unknown_key(&mut rig, 1);
    let (context, _, evaluation, progress) = run(&mut rig);
    progress.unwrap();
    assert_eq!(rig.cursors[0].trace().pending, Some(Boundary::ChildState));
    assert_eq!(rig.cursors[0].stage(), Stage::Select);
    assert!(rig.clips.log.is_empty() && evaluation.pose().is_none());
    assert_eq!(context.flags(), Some(0));
}

#[test]
fn nonzero_body_auxiliary_word_pauses_after_locals_and_mask_before_flags() {
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    assert_eq!(rig.clips.facts.auxiliary_count, 0);
    rig.clips.facts.auxiliary_word = 4;
    let (context, _, evaluation, progress) = run(&mut rig);
    progress.unwrap();
    assert_eq!(rig.cursors[0].trace().pending, Some(Boundary::Auxiliary));
    assert_eq!(rig.cursors[0].stage(), Stage::Auxiliary);
    // The consumer's locals and written mask are kept; 0xC000 is not yet set.
    assert_eq!(evaluation.pose().unwrap().successful_samples(), 1);
    assert_eq!(context.masks()[0], [Some(u32::MAX); 4]);
    assert_eq!(context.flags(), Some(0));
    assert!(!evaluation.committed());
    // A layout auxiliary channel count is a different, earlier boundary.
    let mut rig = Rig::new(&[0, 0x3f00_0000]);
    rig.clips.facts.auxiliary_count = 1;
    run(&mut rig).3.unwrap();
    assert_eq!(
        rig.cursors[0].trace().pending,
        Some(Boundary::FrameAuxiliary)
    );
    assert_eq!(rig.cache.decodes(), 0);
}

/// Makes one record's blend key unwritten (authored test state).
fn unknown_key(rig: &mut Rig, index: usize) {
    let header = rig.store.headers.get_mut(&rig.node).unwrap();
    super::super::initialization::tests::forget_clip_bytes(header, index, 0x14, 4);
}
