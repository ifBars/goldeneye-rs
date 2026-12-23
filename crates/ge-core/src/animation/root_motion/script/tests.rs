use super::*;
use crate::animation::root_motion::{Animator, FLAG_SINGLE_SAMPLE, SlotHeader, sample_root_motion};

/// Independent synthetic type-102 payload: one bone, sparse translation on
/// bone 0, every scalar one linear segment `c0 + c1 * frame / frames`.
fn linear_payload(scalars: [(f32, f32); 6]) -> Vec<u8> {
    let mut metadata = vec![0; 2];
    let mut floats = Vec::new();
    for (c0, c1) in scalars {
        metadata.extend_from_slice(&2u16.to_be_bytes());
        metadata.extend_from_slice(&3u16.to_be_bytes());
        metadata.extend_from_slice(&((3u16 << 6) | 0b11).to_be_bytes());
        floats.extend_from_slice(&c0.to_bits().to_be_bytes());
        floats.extend_from_slice(&c1.to_bits().to_be_bytes());
    }
    while !metadata.len().is_multiple_of(4) {
        metadata.push(0);
    }
    let offset = metadata.len() / 4;
    metadata[..2].copy_from_slice(&(offset as u16).to_be_bytes());
    metadata.extend(floats);
    metadata
}

/// Root walks +2 units of x per frame (c1 = 8 over four frames); no rotation.
fn walk_payload() -> Vec<u8> {
    linear_payload([(0., 8.), (1., 0.), (0., 0.), (0., 0.), (0., 0.), (0., 0.)])
}

fn budget() -> frame::Budget {
    frame::Budget {
        scalar_records: 64,
        keys: 64,
        coefficients: 64,
    }
}

fn body(payload: &[u8], format: u16) -> RootBody<'_> {
    RootBody {
        key: 7,
        frame_rate: 30,
        frames: 4,
        format,
        rotation_count: 1,
        translation_mask: [1, 0, 0, 0],
        auxiliary_count: 0,
        root_bias_bits: [0.0f32, 0.0, 0.5].map(f32::to_bits),
        end_rotation_bits: [0.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        end_translation_bits: [8.0f32, 1.0, 0.5].map(f32::to_bits),
        frame_zero_component: false,
        frame_zero_rotation_bits: Read::Unknown,
        adjust_component: Read::Unknown,
        payload,
    }
}

const KEEP: u16 = 0x3f00;
static KEYS: [Read<u32>; 1] = [Read::Known(0)];

fn node<'a>(clips: &'a [ClipRoot<'a>], flags: u32, position: f32) -> ScriptNode<'a> {
    ScriptNode {
        descriptor: true,
        flags,
        position_bits: position.to_bits(),
        format: Read::Unknown,
        coordinate_bits: Read::Known(0),
        keys: &KEYS[..clips.len().min(1)],
        clips,
    }
}

fn clip(body: RootBody<'_>) -> ClipRoot<'_> {
    ClipRoot {
        start: 0,
        end: 0,
        body: ClipBody::Resident(body),
    }
}

fn request(flags: u32, selectors: &[u32], rate: f32) -> Request {
    Request {
        flags,
        animator_byte_135: 0,
        selectors: selectors.to_vec(),
        animator_108_bits: rate.to_bits(),
    }
}

fn globals(tick: Option<f32>) -> StepGlobals {
    StepGlobals {
        frame_rate_divisor: SOURCE_FRAME_RATE_DIVISOR,
        tick_scale_bits: tick.map_or(Read::Unknown, |t| Read::Known(t.to_bits())),
    }
}

struct Chunks(Read<bool>, Vec<(u64, i32)>);
impl ChunkState for Chunks {
    fn cached_pair(&mut self, body: u64, frame: i32) -> Read<bool> {
        self.1.push((body, frame));
        self.0
    }
}

fn run(
    node: &ScriptNode<'_>,
    request: &Request,
    globals: StepGlobals,
    chunks: Read<bool>,
) -> (Reached<u8>, Vec<RootSample>, Trace) {
    let mut out = vec![None; request.selectors.len()];
    let mut trace = Trace::default();
    let mut chunks = Chunks(chunks, Vec::new());
    let result = sample(
        node,
        request,
        globals,
        &mut chunks,
        budget(),
        &mut out,
        &mut trace,
    )
    .expect("sample");
    (result, out.into_iter().map(Option::unwrap).collect(), trace)
}

fn t(rec: &RootSample) -> [f32; 4] {
    rec.translation
}

#[test]
fn integer_step_samples_current_and_next_frames_with_bias() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    // step = 1.0 (rate) * 30 / 60 * tick 2.0 = one frame; position 0.25 → frame 1.
    let (r, out, trace) = run(
        &node(&clips, 0, 0.25),
        &request(3, &[2, 3], 1.0),
        globals(Some(2.0)),
        Read::Unknown,
    );
    assert_eq!(r, Ok(SAMPLED));
    assert_eq!(t(&out[0]), [2.0, 1.0, 0.5, 0.0]);
    assert_eq!(t(&out[1]), [4.0, 1.0, 0.5, 0.0]);
    assert_eq!(out[1].rotation, [0., 0., 0., 1.]);
    assert_eq!(trace.decodes, 2);
}

#[test]
fn half_frame_step_lerps_cached_pair_or_uses_direct_decoder() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    let n = node(&clips, 0, 0.25);
    let req = request(3, &[2, 3], 1.0);
    let (r, out, cached) = run(&n, &req, globals(Some(1.0)), Read::Known(true));
    assert_eq!(r, Ok(SAMPLED));
    assert_eq!(t(&out[1]), [3.0, 1.0, 0.5, 0.0]);
    assert_eq!(cached.decodes, 3);
    let (r, out, direct) = run(&n, &req, globals(Some(1.0)), Read::Known(false));
    assert_eq!(r, Ok(SAMPLED));
    assert_eq!(t(&out[1]), [3.0, 1.0, 0.5, 0.0]);
    // Current is an integer decode; next is one direct fractional decode.
    assert_eq!(direct.decodes, 2);
    let (r, _, _) = run(&n, &req, globals(Some(1.0)), Read::Unknown);
    assert_eq!(r, Err(Boundary::ChunkState));
}

#[test]
fn tick_scale_is_read_only_without_single_sample_flag() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    let n = node(&clips, 0, 0.5);
    let (r, _, _) = run(&n, &request(3, &[2, 3], 1.0), globals(None), Read::Unknown);
    assert_eq!(r, Err(Boundary::TickScale));
    let (r, out, _) = run(
        &n,
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 1.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(r, Ok(SAMPLED));
    assert_eq!(t(&out[0]), [4.0, 1.0, 0.5, 0.0]);
}

#[test]
fn previous_selector_clamps_at_zero_and_nonlooping_current_clamps_to_limit() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    let (r, out, trace) = run(
        &node(&clips, 0, 0.0),
        &request(3, &[1, 2], 1.0),
        globals(Some(2.0)),
        Read::Unknown,
    );
    assert_eq!(r, Ok(SAMPLED));
    assert_eq!(t(&out[0]), [0.0, 1.0, 0.5, 0.0]);
    assert_eq!(trace.positions, vec![0, 0]);
    // Position 1.0 → current 4.0; non-looping clamps it to last (3.0) when at
    // or past last, and the next selector stays at last.
    let (_, out, trace) = run(
        &node(&clips, 0, 1.0),
        &request(3, &[2, 3], 1.0),
        globals(Some(2.0)),
        Read::Unknown,
    );
    assert_eq!(trace.positions, vec![3.0f32.to_bits(), 3.0f32.to_bits()]);
    assert_eq!(t(&out[0]), t(&out[1]));
}

#[test]
fn half_frame_snap_rounds_near_grid_positions() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    // 0.2495 * 4 = 0.998: remainder 0.498 > 0.49 snaps to 1.0.
    let (_, out, trace) = run(
        &node(&clips, 0, 0.2495),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(trace.positions, vec![1.0f32.to_bits()]);
    assert_eq!(t(&out[0]), [2.0, 1.0, 0.5, 0.0]);
}

#[test]
fn format_fields_select_identity_lane_clears_and_translation_reset() {
    let payload = walk_payload();
    let zero = [clip(body(&payload, 0))];
    let (r, out, trace) = run(
        &node(&zero, 0, 0.25),
        &request(3, &[2, 3], 1.0),
        globals(Some(2.0)),
        Read::Unknown,
    );
    assert_eq!((r, trace.decodes), (Ok(SAMPLED), 0));
    assert!(out.iter().all(|r| *r == RootSample::IDENTITY));
    // Only x translation kept, rotation kept.
    let x_only = [clip(body(&payload, 0x3900))];
    let (_, out, _) = run(
        &node(&x_only, 0, 0.25),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(t(&out[0]), [2.0, 0.0, 0.0, 0.0]);
    // No translation bits: (0,0,0,1) then the node tail clears w.
    let rotation_only = [clip(body(&payload, 0x3800))];
    let (_, out, _) = run(
        &node(&rotation_only, 0, 0.25),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(t(&out[0]), [0.0; 4]);
    // Bit 0x4000 reaches 802e0820 unless component 1 is known absent.
    let adjust = [clip(body(&payload, 0x7f00))];
    let (r, _, _) = run(
        &node(&adjust, 0, 0.25),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(r, Err(Boundary::TranslationAdjust));
    // Rotation field 4 selects order 7, which is not reconstructed.
    let order = [clip(body(&payload, 0x2700))];
    let (r, _, _) = run(
        &node(&order, 0, 0.25),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(r, Err(Boundary::RotationOrder(7)));
}

#[test]
fn child_format_and_request_format_override_body_format() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, 0))];
    let mut n = node(&clips, 0x100, 0.25);
    let req = request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0);
    assert_eq!(
        run(&n, &req, globals(None), Read::Unknown).0,
        Err(Boundary::ChildFormat)
    );
    n.format = Read::Known(KEEP);
    let (_, out, _) = run(&n, &req, globals(None), Read::Unknown);
    assert_eq!(t(&out[0]), [2.0, 1.0, 0.5, 0.0]);
    let n = node(&clips, 0, 0.25);
    let (_, out, _) = run(
        &n,
        &request(0x8000 | u32::from(KEEP) | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(t(&out[0]), [2.0, 1.0, 0.5, 0.0]);
}

#[test]
fn null_descriptor_returns_four_and_null_body_returns_eight() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    let mut n = node(&clips, 0, 0.25);
    n.descriptor = false;
    let (r, out, _) = run(&n, &request(3, &[2, 3], 1.0), globals(None), Read::Unknown);
    assert_eq!(r, Ok(SAMPLED));
    assert!(out.iter().all(|r| *r == RootSample::IDENTITY));
    let null = [ClipRoot {
        start: 0,
        end: 0,
        body: ClipBody::Null,
    }];
    let (r, _, _) = run(
        &node(&null, 0, 0.25),
        &request(3, &[2, 3], 1.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!(r, Ok(NO_SAMPLE));
}

#[test]
fn mirror_flag_negates_translation_x_and_rotation_yz() {
    let payload = linear_payload([(0., 8.), (1., 0.), (0., 0.), (0., 0.), (0.1, 0.), (0.2, 0.)]);
    let clips = [clip(body(&payload, KEEP))];
    let (_, plain, _) = run(
        &node(&clips, 0, 0.25),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    let (_, mirrored, _) = run(
        &node(&clips, 0x1000, 0.25),
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    let (p, m) = (plain[0], mirrored[0]);
    assert_eq!(m.translation[0], -p.translation[0]);
    assert_eq!(m.translation[1..], p.translation[1..]);
    assert_eq!(
        m.rotation,
        [p.rotation[0], -p.rotation[1], -p.rotation[2], p.rotation[3]]
    );
}

#[test]
fn looping_wrap_lerps_end_record_and_past_end_adds_loop_delta() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    // Looping (flag 1): current 3.0 + step 0.5 = 3.5 lies in (last, end):
    // t = 4 - 3.5 = 0.5 between end (8,1,0.5) and last frame (6,1,0.5).
    let (r, out, _) = run(
        &node(&clips, 1, 0.75),
        &request(3, &[2, 3], 1.0),
        globals(Some(1.0)),
        Read::Unknown,
    );
    assert_eq!(r, Ok(SAMPLED));
    assert_eq!(t(&out[0]), [6.0, 1.0, 0.5, 0.0]);
    assert_eq!(t(&out[1]), [7.0, 1.0, 0.5, 0.0]);
    // current 3.0 + step 2.0 = 5.0 ≥ end: frame fmod(5, 4) = 1 plus one loop
    // delta end − frame0 = (8, 0, 0): (2 + 8, 1, 0.5).
    let (_, out, _) = run(
        &node(&clips, 1, 0.75),
        &request(3, &[2, 3], 1.0),
        globals(Some(4.0)),
        Read::Unknown,
    );
    assert_eq!(t(&out[1]), [10.0, 1.0, 0.5, 0.0]);
}

#[test]
fn shifted_selector_applies_only_to_looping_nodes() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    let req = request(3 | 0x40, &[1, 2], 1.0);
    let (_, still, _) = run(
        &node(&clips, 0, 0.25),
        &req,
        globals(Some(2.0)),
        Read::Unknown,
    );
    assert_eq!(t(&still[0]), [0.0, 1.0, 0.5, 0.0]);
    let (_, shifted, _) = run(
        &node(&clips, 1, 0.25),
        &req,
        globals(Some(2.0)),
        Read::Unknown,
    );
    // 1 → 2 (current) and 2 → 3 (next).
    assert_eq!(t(&shifted[0]), [2.0, 1.0, 0.5, 0.0]);
    assert_eq!(t(&shifted[1]), [4.0, 1.0, 0.5, 0.0]);
}

#[test]
fn two_clip_selection_blends_with_fraction() {
    let walk = walk_payload();
    let run_payload = linear_payload([(0., 16.), (1., 0.), (0., 0.), (0., 0.), (0., 0.), (0., 0.)]);
    let clips = [clip(body(&walk, KEEP)), clip(body(&run_payload, KEEP))];
    let keys = [Read::Known(0.0f32.to_bits()), Read::Known(1.0f32.to_bits())];
    let n = ScriptNode {
        coordinate_bits: Read::Known(0.25f32.to_bits()),
        keys: &keys,
        ..node(&clips, 0, 0.25)
    };
    let (r, out, trace) = run(
        &n,
        &request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0),
        globals(None),
        Read::Unknown,
    );
    assert_eq!((r, trace.clips), (Ok(SAMPLED), 2));
    // Frame 1: walk x 2, run x 4; fraction 0.25 → 2.5.
    assert_eq!(t(&out[0]), [2.5, 1.0, 0.5, 0.0]);
}

#[test]
fn frame_zero_component_and_root_translation_gates() {
    let payload = walk_payload();
    let mut b = body(&payload, KEEP);
    b.frame_zero_component = true;
    let clips = [clip(b)];
    let req = request(3 | FLAG_SINGLE_SAMPLE, &[2], 0.0);
    assert_eq!(
        run(&node(&clips, 0, 0.0), &req, globals(None), Read::Unknown).0,
        Err(Boundary::FrameZeroRotation)
    );
    b.frame_zero_rotation_bits = Read::Known([0.0f32, 0.6, 0.0, 0.8].map(f32::to_bits));
    let clips = [clip(b)];
    let (_, out, trace) = run(&node(&clips, 0, 0.0), &req, globals(None), Read::Unknown);
    assert_eq!(trace.decodes, 0);
    assert_eq!(t(&out[0]), [0.0, 0.0, 0.5, 0.0]);
    assert_eq!(out[0].rotation, [0.0, 0.6, 0.0, 0.8]);
    let mut b = body(&payload, KEEP);
    b.translation_mask = [0; 4];
    let clips = [clip(b)];
    assert_eq!(
        run(&node(&clips, 0, 0.25), &req, globals(None), Read::Unknown).0,
        Err(Boundary::RootTranslation)
    );
}

struct Table<'a>(&'a [ScriptNode<'a>]);
impl ScriptNodes<u32> for Table<'_> {
    fn node(&self, node: &u32) -> Result<NodeView<'_>> {
        Ok(match *node {
            0 => NodeView::Base,
            n if (n as usize) <= self.0.len() => NodeView::Script(self.0[n as usize - 1].clone()),
            _ => NodeView::Other,
        })
    }
}

fn animator(head: u32) -> Animator<u32> {
    let empty = SlotHeader {
        head: None,
        weight_bits: 0,
        mask_word0: 0,
    };
    Animator {
        active_count: 1,
        slots: [
            SlotHeader {
                head: Some(head),
                weight_bits: 1.0f32.to_bits(),
                mask_word0: 1,
            },
            empty,
            empty,
            empty,
        ],
        byte_135: 0,
        word_108_bits: 1.0f32.to_bits(),
        byte_8c: 0,
        scale: [1.0; 4],
    }
}

#[test]
fn outer_sampler_yields_one_tick_of_root_motion_and_reports_pauses() {
    let payload = walk_payload();
    let clips = [clip(body(&payload, KEEP))];
    let nodes = [node(&clips, 0, 0.25)];
    let table = Table(&nodes);
    let mut chunks = Chunks(Read::Unknown, Vec::new());
    let mut sampler = Sampler {
        nodes: &table,
        chunks: &mut chunks,
        globals: globals(Some(2.0)),
        budget: budget(),
        trace: Trace::default(),
        pending: None,
    };
    // Channel 3, locomotion flags 3: one frame step of +2 x, no rotation.
    let (byte, delta) = sample_root_motion(&animator(1), &mut sampler, 3, 3).expect("sample");
    assert_eq!(byte, SAMPLED);
    assert_eq!(delta.translation, [2.0, 0.0, 0.0, 0.0]);
    assert_eq!(delta.rotation, [0., 0., 0., 1.]);
    // Base nodes answer 8; unknown classes pause through an error.
    assert_eq!(
        sample_root_motion(&animator(0), &mut sampler, 3, 3)
            .unwrap()
            .0,
        NO_SAMPLE
    );
    assert!(sample_root_motion(&animator(9), &mut sampler, 3, 3).is_err());
    assert_eq!(sampler.pending, Some(Boundary::NodeClass));
}

#[test]
fn quaternion_products_follow_hamilton_order() {
    let a = [0.0, 1.0, 0.0, 0.0];
    let i = [0.0, 0.0, 0.0, 1.0];
    assert_eq!(product_conjugate(a, a), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(product(a, i), a);
    let x = [1.0, 0.0, 0.0, 0.0];
    let y = [0.0, 1.0, 0.0, 0.0];
    assert_eq!(product(x, y), [0.0, 0.0, 1.0, 0.0]);
}
