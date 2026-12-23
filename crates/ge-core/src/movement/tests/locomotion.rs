use super::{body, identity, item};
use crate::animation::frame;
use crate::animation::root_motion::script::{
    self, ChunkState, ClipBody, ClipRoot, NodeView, RootBody, Sampler, ScriptNode, ScriptNodes,
    StepGlobals,
};
use crate::animation::root_motion::{Animator, SlotHeader, sample_root_motion};
use crate::animation::scratch::evaluation::Read;
use crate::movement::commit::{
    PlayerMotion, RootMotionSample, locomotion_stage, root_motion_channel,
};
use crate::movement::locomotion::{
    Context, MODE_CROUCH_AIM_NEGATIVE, MODE_CROUCH_AIM_POSITIVE, MODE_CROUCH_NEGATIVE,
    MODE_CROUCH_POSITIVE, MODE_SECONDARY_FREE, MODE_STAND_NEGATIVE, MODE_STAND_POSITIVE, State,
    secondary_mode_for_aim, select_primary_mode, tick,
};
use crate::movement::stick::{Command, Context as StickContext, intake};
use anyhow::Result;

fn command(movement: [f32; 2]) -> Command {
    Command {
        raw: [0.0; 2],
        movement,
        aim: [0.0; 2],
        look: [0.0; 2],
        word28: 0.0,
        step: 0.0,
        flags: [0; 3],
        buttons: [0; 2],
        word3c: 0,
    }
}

fn initial_state() -> State {
    State {
        approached_magnitude: 0.0,
        low_speed_turn: 1.0,
        direction_coordinate: 0.0,
        direction_latch: -1,
    }
}

fn context(dt: f32) -> Context {
    Context {
        dt,
        speed_factor: 4.2,
        yaw_velocity: 0.0,
        turn_rate: 1.0,
        unclamped_move: false,
        crouched: false,
        aiming: false,
        crouch_aim_variant: false,
        first_person_lateral_scale: 0.0,
        secondary_mode: secondary_mode_for_aim(false),
    }
}

#[test]
fn command_move_reaches_source_parameters_and_both_animator_bindings() {
    let input = intake(
        &command([0.0, 1.0]),
        StickContext {
            look_layout: 0,
            zero_sticks: false,
        },
    )
    .unwrap();
    let out = tick(initial_state(), &input, context(1.0 / 60.0)).unwrap();
    let expected = 0.5 * (1.0 - 0.5f64.powf(1.0 / 6.0) as f32);
    assert!((out.state.approached_magnitude - expected).abs() < 1e-7);
    assert!((out.parameters.speed_coordinate - expected).abs() < 1e-6);
    assert_eq!(out.parameters.direction_coordinate, 0.5);
    assert_eq!(out.primary_mode, MODE_STAND_POSITIVE);
    assert_eq!(
        out.first_person.coordinates[1],
        Some(out.parameters.speed_coordinate)
    );
    assert_eq!(out.first_person.weights[1], Some(1.0));
    assert_eq!(
        out.third_person.weights[2],
        Some(out.parameters.speed_coordinate * 2.0)
    );
    assert_eq!(out.third_person.weights[3], Some(0.0));
    assert_eq!(out.third_person.coordinates[2], Some(0.5));
    assert_eq!(out.third_person.coordinates[3], Some(0.5));
    assert_eq!(
        out.first_person.coordinates[0],
        Some(out.parameters.lateral_coordinate)
    );
    assert_eq!(
        out.third_person.coordinates[0],
        Some(out.parameters.lateral_coordinate)
    );
    assert_eq!(
        out.third_person.coordinates[1],
        Some(out.parameters.lateral_coordinate)
    );

    let mut limited = context(1.0 / 60.0);
    limited.first_person_lateral_scale = 1.0;
    let limited = tick(initial_state(), &input, limited).unwrap();
    assert_eq!(limited.first_person.coordinates[0], Some(0.5));
    assert!(limited.third_person.coordinates[0].unwrap() > 0.5);
}

#[test]
fn direction_hysteresis_and_crouch_aim_pairs_preserve_source_boundaries() {
    assert_eq!(
        select_primary_mode(0.335, -1, false, false).unwrap(),
        (MODE_STAND_POSITIVE, 1)
    );
    assert_eq!(
        select_primary_mode(0.825, 1, true, false).unwrap(),
        (MODE_CROUCH_POSITIVE, 1)
    );
    assert_eq!(
        select_primary_mode(0.825, -1, true, false).unwrap(),
        (MODE_CROUCH_NEGATIVE, -1)
    );
    assert_eq!(
        select_primary_mode(0.84, 1, true, true).unwrap(),
        (MODE_CROUCH_AIM_NEGATIVE, -1)
    );
    assert_eq!(
        select_primary_mode(0.5, -1, true, true).unwrap(),
        (MODE_CROUCH_AIM_POSITIVE, 1)
    );
    assert_eq!(secondary_mode_for_aim(false), MODE_SECONDARY_FREE);
    assert_ne!(secondary_mode_for_aim(false), secondary_mode_for_aim(true));
    assert_eq!(
        select_primary_mode(0.1, 1, false, false).unwrap().0,
        MODE_STAND_NEGATIVE
    );

    let input = intake(
        &command([0.0, 1.0]),
        StickContext {
            look_layout: 0,
            zero_sticks: false,
        },
    )
    .unwrap();
    let mut not_crouched = context(1.0 / 60.0);
    not_crouched.aiming = true;
    not_crouched.crouch_aim_variant = true;
    assert_eq!(
        tick(initial_state(), &input, not_crouched)
            .unwrap()
            .primary_mode,
        MODE_STAND_POSITIVE
    );
}

/// Independent synthetic type-102 payload. Each scalar is one authored linear
/// segment `c0 + c1 * frame / 4`; no source animation bytes are used.
fn linear_payload(x_per_clip: f32) -> Vec<u8> {
    let scalars = [
        (0.0, x_per_clip),
        (0.0, 0.0),
        (0.0, 0.0),
        (0.0, 0.0),
        (0.0, 0.0),
        (0.0, 0.0),
    ];
    let mut metadata = vec![0; 2];
    let mut floats = Vec::new();
    for (c0, c1) in scalars {
        metadata.extend_from_slice(&2u16.to_be_bytes());
        metadata.extend_from_slice(&3u16.to_be_bytes());
        metadata.extend_from_slice(&((3u16 << 6) | 0b11).to_be_bytes());
        floats.extend_from_slice(&f32::to_bits(c0).to_be_bytes());
        floats.extend_from_slice(&f32::to_bits(c1).to_be_bytes());
    }
    while !metadata.len().is_multiple_of(4) {
        metadata.push(0);
    }
    let offset = metadata.len() / 4;
    metadata[..2].copy_from_slice(&(offset as u16).to_be_bytes());
    metadata.extend(floats);
    metadata
}

fn root_body(payload: &[u8], key: u64, end_x: f32) -> RootBody<'_> {
    RootBody {
        key,
        frame_rate: 30,
        frames: 4,
        format: 0x3f00,
        rotation_count: 1,
        translation_mask: [1, 0, 0, 0],
        auxiliary_count: 0,
        root_bias_bits: [0.0f32; 3].map(f32::to_bits),
        end_rotation_bits: [0.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        end_translation_bits: [end_x, 0.0, 0.0].map(f32::to_bits),
        frame_zero_component: false,
        frame_zero_rotation_bits: Read::Unknown,
        adjust_component: Read::Unknown,
        payload,
    }
}

fn script_node<'a>(clip: &'a [ClipRoot<'a>], coordinate: f32) -> ScriptNode<'a> {
    static KEY: [Read<u32>; 1] = [Read::Known(0)];
    ScriptNode {
        descriptor: true,
        flags: 0,
        position_bits: 0.25f32.to_bits(),
        format: Read::Unknown,
        coordinate_bits: Read::Known(coordinate.to_bits()),
        keys: &KEY,
        clips: clip,
    }
}

struct Nodes<'a>([ScriptNode<'a>; 2]);

impl ScriptNodes<usize> for Nodes<'_> {
    fn node(&self, node: &usize) -> Result<NodeView<'_>> {
        Ok(NodeView::Script(self.0[*node].clone()))
    }
}

struct Uncached;

impl ChunkState for Uncached {
    fn cached_pair(&mut self, _body: u64, _frame: i32) -> Read<bool> {
        Read::Known(false)
    }
}

fn slot(head: Option<usize>, weight: f32) -> SlotHeader<usize> {
    SlotHeader {
        head,
        weight_bits: weight.to_bits(),
        mask_word0: 1,
    }
}

fn motion(dt: f32, mode_hash: u32) -> PlayerMotion {
    PlayerMotion {
        dt,
        local_velocity: [0.0; 4],
        angular_velocity: [0.0; 4],
        world_displacement: [0.0; 4],
        angular_displacement: [0.0; 4],
        root_motion_enabled: true,
        facing_override: None,
        mode_hash,
        local_velocity_copy: [0.0; 4],
        accumulated_displacement: [0.0; 4],
    }
}

#[test]
fn stick_tick_blends_fractional_root_motion_and_commits_translation() {
    let dt = 1.0 / 60.0;
    let input = intake(
        &command([0.0, 1.0]),
        StickContext {
            look_layout: 0,
            zero_sticks: false,
        },
    )
    .unwrap();
    let tick = tick(initial_state(), &input, context(dt)).unwrap();

    let idle_payload = linear_payload(0.0);
    let walk_payload = linear_payload(8.0); // two authored units per full frame
    let idle_clip = [ClipRoot {
        start: 0,
        end: 0,
        body: ClipBody::Resident(root_body(&idle_payload, 1, 0.0)),
    }];
    let walk_clip = [ClipRoot {
        start: 0,
        end: 0,
        body: ClipBody::Resident(root_body(&walk_payload, 2, 8.0)),
    }];
    let nodes = Nodes([
        script_node(&idle_clip, tick.third_person.coordinates[0].unwrap()),
        script_node(&walk_clip, tick.third_person.coordinates[2].unwrap()),
    ]);
    let walk_weight = tick.third_person.weights[2].unwrap();
    let animator = Animator {
        active_count: 3,
        slots: [
            slot(Some(0), 1.0),
            slot(None, 0.0),
            slot(Some(1), walk_weight),
            slot(None, 0.0),
        ],
        byte_135: 0,
        word_108_bits: 1.0f32.to_bits(),
        byte_8c: 0,
        scale: [1.0; 4],
    };
    let mut chunks = Uncached;
    let mut sampler = Sampler {
        nodes: &nodes,
        chunks: &mut chunks,
        globals: StepGlobals {
            frame_rate_divisor: script::SOURCE_FRAME_RATE_DIVISOR,
            tick_scale_bits: Read::Known((dt * 60.0).to_bits()),
        },
        budget: frame::Budget {
            scalar_records: 128,
            keys: 16,
            coefficients: 128,
        },
        trace: script::Trace::default(),
        pending: None,
    };
    let (_, root) = sample_root_motion(
        &animator,
        &mut sampler,
        root_motion_channel(tick.primary_mode),
        3,
    )
    .unwrap();
    // At 30 fps and a 60 Hz tick the next selector is frame 1.5. The direct
    // fractional decoder produces one authored unit, then the TP weight scales it.
    assert!((root.translation[0] - walk_weight).abs() < 1e-5);
    assert_eq!(sampler.pending, None);
    assert_eq!(sampler.trace.decodes, 4);

    let mut player = motion(dt, tick.primary_mode);
    let mut item = item();
    let mut body = body();
    locomotion_stage(
        &mut player,
        &mut item,
        Some(&mut body),
        false,
        Some(RootMotionSample::from_root(&root)),
        &|_| Ok(identity()),
    )
    .unwrap();
    assert!((body.displacement[0] - walk_weight).abs() < 1e-5);
    assert!(body.displacement[0] > 0.0);
    assert!((player.local_velocity[0] * dt - body.displacement[0]).abs() < 1e-5);
}
