use super::super::effects::Flipbook;
use super::*;
use ge_assets::{
    effect::{EffectKind, EffectScript},
    frontend_script,
};
use ge_core::effects::ParticleSpec;

fn book(first: usize) -> Flipbook {
    Flipbook {
        first,
        count: 2,
        per_second: 10.,
    }
}

fn corner(position: Vector) -> Vertex {
    Vertex {
        position,
        uv: [0.; 2],
        color: [100; 4],
        color_index: 0,
        position_index: 0,
        normal_index: 0,
        packed_normal_raw: 0,
    }
}

fn triangle(facing: Facing) -> Arc<Vec<MeshBatch>> {
    Arc::new(vec![MeshBatch {
        book: book(4),
        blend: Blend::Add,
        facing,
        corners: [[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]]
            .map(corner)
            .into(),
    }])
}

fn item(kind: EffectKind, start: i16, duration: i16) -> EffectItem {
    EffectItem {
        kind,
        start,
        duration,
        position: vec![frontend_script::Key {
            time: 0.,
            value: [0., 0., 3.],
        }],
        turn: Vec::new(),
        scale: Vec::new(),
        color: Vec::new(),
        alpha: vec![frontend_script::Key {
            time: 0.,
            value: [0.5],
        }],
    }
}

/// One sprite, two units across, that lives a tenth of a second.
fn puff() -> Arc<ParticleLook> {
    Arc::new(ParticleLook {
        spec: Arc::new(ParticleSpec {
            looks: 1,
            stops_for_good: true,
            random_turn: [false; 3],
            shared_size: false,
            delay_seconds: 0.,
            seconds_per_tick: 1. / 60.,
            producing_seconds: [0., 1.],
            start: [[0.; 3]; 2],
            size: [[2.; 3], [0.; 3]],
            velocity_add: [0.; 3],
            velocity_multiply: [1.; 3],
            angle_a: [0.; 2],
            angle_b: [0.; 2],
            speed: [0.; 2],
            life_seconds: [0.1, 0.],
            per_tick: 1.,
            most: 1,
            stays_in_world: true,
            keys: Default::default(),
        }),
        blend: Blend::Alpha,
        sort_bias: 0.,
        looks: vec![Look::Sprite(book(0))],
        along: false,
    })
}

/// A mesh on the second of four frames at thirty a second, and a puff.
fn effect(facing: Facing) -> Arc<Effect> {
    Arc::new(Effect {
        script: EffectScript {
            frames_per_second: 30.,
            frames: 4,
            items: vec![
                item(EffectKind::Mesh(0), 1, 1),
                item(EffectKind::Particles(0), 0, 2),
            ],
        },
        shown: vec![
            Some(Shown::Mesh(triangle(facing))),
            Some(Shown::Particles(puff())),
        ],
    })
}

fn after(ticks: usize, facing: Facing) -> Run {
    let mut run = Run::new(effect(facing));
    let mut random = Random::new(1);
    for _ in 0..ticks {
        run.tick(&Frame::default(), &mut random).unwrap();
    }
    run
}

/// From two units up at the origin, along Z with X to the right.
const EYE: Vector = [0., 0., 0.];
#[rustfmt::skip]
const MATRIX: [f32; 16] = [
    1., 0., 0., 0.,
    0., 1., 0., 0.,
    0., 0., 1., 1.,
    0., 0., -1., 0.,
];

fn seen(run: Run, sight: Sight) -> Vec<EffectBatch> {
    batches(&[run], &Frame::default(), sight, EYE, &MATRIX).unwrap()
}

#[test]
fn an_item_shows_on_its_own_frames() {
    let images = |ticks| -> Vec<usize> {
        seen(after(ticks, Facing::Fixed), Sight::All)
            .iter()
            .map(|batch| batch.image)
            .collect()
    };
    assert_eq!(images(1), [0]);
    // Two ticks are one frame. Both are as far away; the mesh came first.
    assert_eq!(images(2), [4, 0]);
    assert_eq!(images(4), [0]);
}

#[test]
fn an_effect_is_over_when_its_last_particle_is_gone() {
    assert!(!after(6, Facing::Fixed).over());
    assert!(after(9, Facing::Fixed).over());
}

#[test]
fn a_sprite_faces_the_viewer_with_its_top_up() {
    let batch = seen(after(1, Facing::Fixed), Sight::All).remove(0);
    let corners: Vec<_> = batch.corners.iter().map(|v| (v.position, v.uv)).collect();
    assert_eq!(corners[0], ([-1., 1., 3.], [0., 0.]));
    assert_eq!(corners[2], ([1., -1., 3.], [1., 1.]));
    assert_eq!(batch.corners[0].color, [128, 128, 128, 127]);
}

#[test]
fn a_mesh_turns_only_as_it_asks() {
    let last = |facing| {
        let batch = seen(after(2, facing), Sight::All).remove(0);
        assert_eq!(batch.corners[0].color, [100, 100, 100, 50]);
        batch.corners[2].position
    };
    assert_eq!(last(Facing::Fixed), [0., 0., 4.]);
    // Ahead of the viewer is Z here too.
    assert_eq!(last(Facing::Viewer), [0., 0., 4.]);
    let eye = Eye::new([0., 5., 0.], &MATRIX).unwrap();
    let flat = eye.facing(Facing::AboutLength, &Frame::default());
    assert_eq!(flat.axes[2], [0., 0., 1.]);
    // Its flat side is towards an eye above it.
    assert!(flat.axes[0][1].abs() < 1e-6);
}

#[test]
fn near_and_far_effects_split_at_the_arms() {
    let count = |sight| seen(after(1, Facing::Fixed), sight).len();
    assert_eq!((count(Sight::Near), count(Sight::Far)), (0, 1));
}
