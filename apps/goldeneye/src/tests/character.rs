use super::{arms::ArmsSet, player::BodySet, *};
use ge_assets::skin::parts::Influence;
use ge_core::combat::{GunId, SwitchProgress};

/// Bones whose root alone is moved, to `x` and `height`.
fn moved(x: f32, height: f32) -> Vec<LocalPose> {
    let mut locals = vec![
        LocalPose {
            translation_bits: [0; 4],
            quaternion_bits: [0f32, 0., 0., 1.].map(f32::to_bits),
        };
        4
    ];
    locals[0].translation_bits[..2].copy_from_slice(&[x, height].map(f32::to_bits));
    locals
}

fn clip(frames: &[[f32; 2]]) -> Clip {
    Clip {
        frames_per_second: 2.,
        frames: frames.iter().map(|&[x, y]| moved(x, y)).collect(),
    }
}

/// Four bones on one spot with a corner a unit ahead of the root, moved by
/// `bone`.
fn rig(bone: u8) -> Rig {
    let bones: Vec<_> = (0..4)
        .map(|bone| BoneInput {
            parent: if bone == 0 { u16::MAX } else { 0 },
            range_end: if bone == 0 { 3 } else { bone },
            auxiliary_raw: [0; 2],
        })
        .collect();
    Rig {
        scene: scene(Geometry {
            texture_bindings: Vec::new(),
            meshes: 1,
            splits: 0,
            zone_links: 0,
            shared_visits: 0,
            bounds: [[0.; 3]; 2],
            material_references: Vec::new(),
            batches: Vec::new(),
            vertices: vec![Vertex {
                position: [0., 0., 1.],
                uv: [0.; 2],
                color: [255; 4],
                color_index: 0,
                position_index: 0,
                normal_index: 0,
                packed_normal_raw: 0,
            }],
            indices: Vec::new(),
        }),
        influences: vec![Influence {
            bones: [bone, bone],
            weights_raw: [0x2000, 0],
        }],
        materials: BTreeMap::new(),
        skeleton: Skeleton::initialize(
            &bones,
            skeleton::Budget {
                bones: 4,
                parent_visits: 16,
            },
        )
        .unwrap(),
        joints: vec![[0.; 3]; 4],
        gun: GunModel::default(),
    }
}

const GUN: GunId = GunId {
    inventory_key: 1,
    attachments: 0,
};
const OTHER: GunId = GunId {
    inventory_key: 2,
    ..GUN
};
const HELD: Grip = Grip {
    gun: Some(GUN),
    raised: 0.,
    shots: 0,
    switch: None,
    reload: None,
    empty: false,
    hit: None,
};

/// Fire and reload clips lift the root by another 1 and 2.
fn body(standing: f32, crouched: f32) -> BodySet {
    let both = |extra: f32, frames: usize| {
        [standing, crouched].map(|height| clip(&vec![[0., height + extra]; frames]))
    };
    BodySet {
        rig: rig(0),
        poses: both(0., 1),
        fire: both(1., 3),
        reload: both(2., 3),
    }
}

/// Each clip lifts the root to its own height: 0 and 20 for the poses, 30 for
/// a death, 40 to 60 in the air, and 100 times (1 + direction) plus the gait for a step. Steps also
/// carry it 7 units aside.
fn model() -> Model {
    Model {
        guns: vec![(GUN, body(0., 20.)), (OTHER, body(5., 25.))],
        die: clip(&[[0., 30.], [0., 31.]]),
        calm: None,
        flinch: None,
        air: [
            clip(&[[0., 40.]]),
            clip(&[[0., 50.]]),
            clip(&[[0., 60.], [0., 60.]]),
        ],
        steps: (0..8)
            .map(|direction| {
                std::array::from_fn(|gait| {
                    let height = (100 * (1 + direction) + gait) as f32;
                    clip(&[[7., height], [7., height]])
                })
            })
            .collect(),
    }
}

fn at(x: f32, yaw: f32) -> Placement {
    Placement {
        position: [x, 5., 0.],
        yaw,
    }
}

#[track_caller]
fn near(actual: [f32; 3], expected: [f32; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-4, "{actual:?} differs from {expected:?}");
    }
}

#[test]
fn a_model_turns_about_its_feet_and_faces_its_yaw() {
    let quarter = std::f32::consts::FRAC_PI_2;
    let corner = Animator::default()
        .step(&model(), at(3., quarter), Stance::Standing, HELD, 0.)
        .unwrap()[0]
        .position;
    near(corner, [4., 5., 0.]);
}

#[test]
fn clips_blend_between_frames_and_wrap_or_hold_at_the_end() {
    let rising = clip(&[[0., 0.], [0., 1.], [0., 0.]]);
    let height =
        |seconds, looping| f32::from_bits(rising.at(seconds, looping)[0].translation_bits[1]);
    assert_eq!(height(0.25, true), 0.5);
    assert_eq!(height(0.5, true), 1.);
    assert_eq!(height(0.75, true), 0.5);
    assert_eq!(height(1., true), 0.);
    assert_eq!(height(-0.25, true), 0.5);
    assert_eq!(height(9., false), 0.);
}

#[test]
fn a_blend_turns_the_short_way_between_opposite_signs() {
    let mut from = moved(0., 0.);
    let mut to = moved(0., 0.);
    let turned = |angle: f32, sign: f32| {
        [0., (angle / 2.).sin() * sign, 0., (angle / 2.).cos() * sign].map(f32::to_bits)
    };
    from[0].quaternion_bits = turned(0.2, 1.);
    to[0].quaternion_bits = turned(0.4, -1.);
    let middle = blend(&from, &to, 0.5)[0]
        .quaternion_bits
        .map(f32::from_bits);
    for (a, b) in middle.into_iter().zip(turned(0.3, 1.).map(f32::from_bits)) {
        assert!((a - b).abs() < 1e-5);
    }
}

/// Moves for a second at `velocity` over the ground, then returns the model's
/// corner relative to where it stands, and the animator.
fn walked(model: &Model, velocity: [f32; 2], yaw: f32, stance: Stance) -> ([f32; 3], Animator) {
    let mut animator = Animator::default();
    let dt = 1. / 60.;
    let mut placement = at(0., yaw);
    let mut corner = [0.; 3];
    for _ in 0..60 {
        placement.position[0] += velocity[0] * dt;
        placement.position[2] += velocity[1] * dt;
        corner = animator.step(model, placement, stance, HELD, dt).unwrap()[0].position;
    }
    (subtract(corner, placement.position), animator)
}

fn subtract(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

#[test]
fn legs_follow_the_direction_and_speed_without_drifting_off() {
    use Stance::{Crouched, Standing};
    let model = model();
    let quarter = std::f32::consts::FRAC_PI_2;
    for (velocity, yaw, stance, height) in [
        ([0., 4.], 0., Standing, 100.),
        ([0., 2.], 0., Standing, 101.),
        ([3., 3.], 0., Standing, 200.),
        ([4., 0.], 0., Standing, 300.),
        ([0., -4.], 0., Standing, 500.),
        ([-4., 0.], 0., Standing, 700.),
        // Facing +X, its right is -Z.
        ([4., 0.], quarter, Standing, 100.),
        ([0., -4.], quarter, Standing, 300.),
        ([0., 2.2], 0., Crouched, 102.),
        ([0., 1.], 0., Crouched, 103.),
    ] {
        let (corner, _) = walked(&model, velocity, yaw, stance);
        assert!(
            (corner[1] - height).abs() < 1e-3,
            "{velocity:?} {yaw} {stance:?} gives {corner:?}"
        );
        assert!(corner[0].hypot(corner[2]) < 1.01, "carried off: {corner:?}");
    }
}

#[test]
fn the_upper_body_keeps_the_weapon_pose_while_the_legs_move() {
    let mut model = model();
    model.guns[0].1.rig = rig(3);
    let lifted = |clip: &mut Clip, height: f32| {
        for frame in &mut clip.frames {
            frame[3].translation_bits[1] = height.to_bits();
        }
    };
    lifted(&mut model.guns[0].1.poses[0], 3.);
    lifted(&mut model.steps[0][0], 50.);
    let (corner, _) = walked(&model, [0., 4.], 0., Stance::Standing);
    near(corner, [0., 103., 1.]);
}

#[test]
fn stopping_or_spawning_elsewhere_stands() {
    let model = model();
    let (_, mut animator) = walked(&model, [0., 4.], 0., Stance::Standing);
    assert!(animator.action.step.is_some());
    let step = |animator: &mut Animator, x| {
        animator
            .step(&model, at(x, 0.), Stance::Standing, HELD, 1. / 60.)
            .unwrap()[0]
            .position
    };
    // A second update in the same instant changes nothing.
    let before = format!("{animator:?}");
    animator
        .step(&model, at(9., 0.), Stance::Standing, HELD, 0.)
        .unwrap();
    assert_eq!(before, format!("{animator:?}"));
    step(&mut animator, 50.);
    assert_eq!(animator.action.step, None);
    for _ in 0..30 {
        step(&mut animator, 50.);
    }
    near(step(&mut animator, 50.), [50., 5., 1.]);
}

/// Arms whose clips put the root, a unit behind the corner, at the camera
/// bone's own place, each at its own height.
fn arms() -> Arms {
    let at = |height| clip(&[[0., height]; 3]);
    let set = |own: f32| ArmsSet {
        rig: rig(0),
        idle: vec![
            (0., at(own)),
            (0.5, at(own)),
            (0.7, at(own + 1.)),
            (1., at(own + 2.)),
        ],
        aimed: at(own + 10.),
        fire: [at(own + 20.), at(own + 30.)],
        reload: at(own + 40.),
        lower: at(own + 50.),
        raise: at(own + 60.),
    };
    Arms {
        guns: vec![(GUN, set(0.)), (OTHER, set(100.))],
        camera: 0,
    }
}

#[test]
fn arms_sit_on_the_view_wherever_it_looks() {
    let mut arms = arms();
    // The corner is one unit ahead of the camera bone, which looks along -Z.
    arms.guns[0].1.rig.scene.geometry.vertices[0].position = [0.25, 0.5, -1.];
    let view = |target: [f32; 3]| ge_core::camera::CameraView {
        eye: [10., 20., 30.],
        target,
        up: [0., 1., 0.],
        fov_degrees: 50.,
    };
    let mut motion = ArmsMotion::default();
    motion.step(&arms, HELD, [0.; 3], 0.01).unwrap();
    let corner = |target| arms.corners(&motion, &view(target)).unwrap()[0].position;
    near(corner([10., 20., 25.]), [10.25, 20.5, 29.]);
    // Looking along +X, right is +Z.
    near(corner([12., 20., 30.]), [11., 20.5, 30.25]);
    assert!(arms.corners(&motion, &view([10., 20., 30.])).is_err());
}

#[test]
fn arms_play_what_the_player_does() {
    let arms = arms();
    let height = |motion: &ArmsMotion| {
        let set = &arms.guns[arms.held(motion.gun()).unwrap()].1;
        f32::from_bits(motion.locals(set)[0].translation_bits[1])
    };
    let mut motion = ArmsMotion::default();
    let mut x = 0.;
    let mut play = |grip, speed: f32, frames| {
        for _ in 0..frames {
            x += speed / 60.;
            motion.step(&arms, grip, [x, 0., 0.], 1. / 60.).unwrap();
        }
        height(&motion)
    };
    let close = |a: f32, b: f32| assert!((a - b).abs() < 0.05, "{a} is not {b}");
    close(play(HELD, 0., 10), 0.);
    close(play(HELD, 2., 60), 1.);
    close(play(HELD, 4.2, 60), 2.);
    let aimed = Grip { raised: 1., ..HELD };
    close(play(aimed, 0., 60), 10.);
    // A shot shows at once, then the arms settle again.
    let fired = Grip { shots: 1, ..HELD };
    close(play(fired, 0., 1), 20.);
    close(
        play(
            Grip {
                raised: 1.,
                ..fired
            },
            0.,
            1,
        ),
        30.,
    );
    close(play(fired, 0., 90), 0.);
    let reload = Grip {
        reload: Some(0.5),
        ..fired
    };
    let halfway = play(reload, 0., 3);
    assert!(halfway > 1. && halfway < 39., "{halfway} jumps");
    close(play(reload, 0., 30), 40.);
    let switch = |gun, progress| Grip {
        gun: Some(gun),
        switch: Some(progress),
        ..fired
    };
    close(play(switch(GUN, SwitchProgress::Lowering(0.)), 0., 30), 50.);
    // The next gun starts its own clip without a mix from the last one's.
    close(
        play(switch(OTHER, SwitchProgress::Raising(0.)), 0., 1),
        160.,
    );
}

#[test]
fn a_character_fires_reloads_and_shows_the_gun_in_hand() {
    let model = model();
    let mut animator = Animator::default();
    let mut height = |stance, grip, frames| {
        let mut height = 0.;
        for _ in 0..frames {
            height = animator
                .step(&model, at(0., 0.), stance, grip, 1. / 60.)
                .unwrap()[0]
                .position[1];
        }
        height - 5.
    };
    assert_eq!(height(Stance::Standing, HELD, 10), 0.);
    let fired = Grip { shots: 1, ..HELD };
    assert_eq!(height(Stance::Standing, fired, 1), 1.);
    assert_eq!(height(Stance::Standing, fired, 90), 0.);
    let reload = Grip {
        reload: Some(0.5),
        ..fired
    };
    assert_eq!(height(Stance::Crouched, reload, 30), 22.);
    let other = Grip {
        gun: Some(OTHER),
        ..fired
    };
    assert_eq!(height(Stance::Standing, other, 30), 5.);
    // Dying drops the arsenal, but the body keeps its gun.
    let empty = Grip::default();
    height(Stance::Dead, empty, 1);
    assert_eq!(animator.gun(), Some(OTHER));
}

#[test]
fn a_fall_leaves_the_ground_drops_and_lands() {
    let model = model();
    let mut animator = Animator::default();
    let mut height = |stance, frames| {
        let mut height = 0.;
        for _ in 0..frames {
            height = animator
                .step(&model, at(0., 0.), stance, HELD, 1. / 60.)
                .unwrap()[0]
                .position[1];
        }
        height - 5.
    };
    assert!(height(Stance::Falling, 9) > 30.);
    assert_eq!(height(Stance::Falling, 30), 50.);
    assert_eq!(height(Stance::Standing, 20), 60.);
    assert_eq!(height(Stance::Standing, 30), 0.);
}

#[test]
fn a_dead_character_falls_once_and_stays_down() {
    let model = model();
    let mut animator = Animator::default();
    let mut height = 0.;
    for _ in 0..120 {
        height = animator
            .step(&model, at(0., 0.), Stance::Dead, HELD, 1. / 60.)
            .unwrap()[0]
            .position[1];
    }
    assert_eq!(height, 36.);
}

/// The one-corner model as a 2 by 2 red square, with clips that stand still.
fn square() -> Model {
    let mut model = model();
    model.guns.truncate(1);
    let corner = model.guns[0].1.rig.scene.geometry.vertices.remove(0);
    let corners = [[-1., 0.], [1., 0.], [1., 2.], [-1., 2.]];
    model.guns[0].1.rig.scene.geometry.vertices = corners
        .map(|[x, y]| Vertex {
            position: [x, y, 0.],
            ..corner
        })
        .into();
    model.guns[0].1.rig.scene.geometry.indices = vec![0, 1, 2, 0, 2, 3];
    model.guns[0].1.rig.influences = vec![model.guns[0].1.rig.influences[0]; 4];
    model.guns[0].1.rig.scene.geometry.texture_bindings = vec![7];
    model.guns[0].1.rig.scene.geometry.batches = vec![ge_assets::scene::Batch {
        model: std::array::from_fn(|i| if i % 5 == 0 { 1. } else { 0. }),
        sort_priority: 0,
        placement_index: None,
        follows_camera: false,
        entity_address: 0,
        entity_flags: 0,
        index_format_raw: 0,
        binding_index: 0,
        raw_binding_index: 0,
        // Seen from both sides.
        flags: 0x40,
        transparency: 0,
        declared_triangles: 2,
        unknown_words: [0; 5],
        first_index: 0,
        index_count: 6,
    }];
    model.guns[0].1.rig.materials.insert(
        0,
        MaterialImage {
            image: ge_assets::tpl::RgbaImage {
                width: 1,
                height: 1,
                pixels: vec![255, 0, 0, 255],
            },
            wrap_s: 0,
            wrap_t: 0,
            motion: Default::default(),
        },
    );
    model
}

#[test]
#[ignore = "requires a native graphics adapter; run explicitly on a local graphics host"]
fn each_view_draws_the_other_player_where_they_stand() {
    pollster::block_on(async {
        let adapter = wgpu::Instance::default()
            .request_adapter(&Default::default())
            .await
            .unwrap();
        let (device, queue) = adapter.request_device(&Default::default()).await.unwrap();
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 64,
                height: 128,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color = target.create_view(&Default::default());
        let depth = ge_render::depth_texture(&device, 64, 128)
            .unwrap()
            .create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let mut drawn =
            DrawnPlayers::upload(&device, &queue, vec![square(), square()], format).unwrap();
        // The second player stands 40 units away, so each view finds only the
        // player it looks at.
        for (player, x) in [(0, 0.), (1, 40.)] {
            let placement = Placement {
                position: [x, 0., 0.],
                yaw: 0.,
            };
            drawn
                .update(
                    &queue,
                    player,
                    Some((placement, Stance::Standing)),
                    HELD,
                    0.,
                )
                .unwrap();
        }
        let look = |x: f32| {
            ge_render::camera::Camera {
                eye: [x, 1., 5.],
                target: [x, 1., 0.],
                vertical_fov_degrees: 50.,
                near: 0.1,
                far: 100.,
            }
            .matrix(1.)
            .unwrap()
        };
        for (index, player, x) in [(0, 1, 40.), (1, 0, 40.)] {
            let view = ge_render::ViewTarget {
                index,
                rect: [0, 64 * index as u32, 64, 64],
            };
            assert!(
                drawn
                    .encode(
                        &queue,
                        &mut encoder,
                        [&color, &depth],
                        player,
                        look(x),
                        view
                    )
                    .unwrap()
            );
        }
        queue.submit(Some(encoder.finish()));
        let image = ge_render::readback(&device, &queue, &target).unwrap();
        let red = |row: usize| image.pixels[(row * 64 + 32) * 4] > 200;
        assert!(red(32), "the top view looks at the second player");
        assert!(!red(96), "the bottom view looks away from the first");
        // A player without a pose falls where they last stood. One who never
        // had a pose is not drawn.
        drawn.update(&queue, 1, None, HELD, 1.).unwrap();
        assert!(drawn.players[1].posed.is_some());
        let mut unseen = DrawnPlayers::upload(&device, &queue, vec![square()], format).unwrap();
        unseen.update(&queue, 0, None, HELD, 1.).unwrap();
        assert!(unseen.players[0].posed.is_none());
        // A wall fills the target up close; arms still draw over it, and only
        // in their own view.
        let sets = [(); 2].map(|()| {
            let mut set = arms();
            set.guns[0].1.rig = square().guns.remove(0).1.rig;
            for vertex in &mut set.guns[0].1.rig.scene.geometry.vertices {
                vertex.position[1] -= 1.;
                vertex.position[2] = -5.;
            }
            set.guns.truncate(1);
            set
        });
        let mut arms = DrawnArms::upload(&device, &queue, sets.into(), format).unwrap();
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let camera = ge_core::camera::CameraView {
            eye: [40., 1., 5.],
            target: [40., 1., 0.],
            up: [0., 1., 0.],
            fov_degrees: 50.,
        };
        let view = ge_render::ViewTarget {
            index: 1,
            rect: [0, 64, 64, 64],
        };
        arms.encode(
            &queue,
            &mut encoder,
            [&color, &depth],
            Hands {
                camera: &camera,
                matrix: look(40.),
                position: [0.; 3],
                grip: HELD,
                seconds: 0.,
            },
            view,
        )
        .unwrap();
        queue.submit(Some(encoder.finish()));
        let image = ge_render::readback(&device, &queue, &target).unwrap();
        let red = |row: usize| image.pixels[(row * 64 + 32) * 4] > 200;
        assert!(red(96), "the bottom view shows its own arms");
        assert!(!red(32), "the top view does not");
        assert!(validation.pop().await.is_none());
    });
}

#[test]
fn a_carried_mesh_follows_its_bone_and_keeps_its_own_textures() {
    let mut mesh = square().guns.remove(0).1.rig.scene.geometry;
    let mut influences = Vec::new();
    carry(&mut mesh, &mut influences, 1, 5);
    assert_eq!(mesh.batches[0].binding_index, 5);
    // The bone lies on its side: its own x axis points up, from (2, 3, 0).
    let joint = BoneMatrix([[0., -1., 0., 3.], [1., 0., 0., 3.], [0., 0., 1., 0.]]);
    let still = BoneMatrix([[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]]);
    let palette = [still, joint];
    let [x, y, z] = mesh.vertices[1].position;
    let posed = skinning::position(
        &palette,
        influences[1].bones,
        influences[1].weights(),
        // The joint is one up in the bind pose.
        [x, y + 1., z],
    )
    .unwrap();
    near(posed, [2., 4., 0.]);
}

#[test]
fn skins_drawn_together_keep_their_own_textures() {
    let skin = || {
        let mut skin = square().guns.remove(0).1.rig.scene.geometry;
        skin.texture_bindings = vec![1, 2];
        skin.batches[0].binding_index = 1;
        // A small part with a texture of its own.
        let mut small = skin.batches[0].clone();
        small.binding_index = 0;
        small.index_count = 3;
        skin.batches[0].index_count = 6;
        skin.batches.insert(0, small);
        skin
    };
    let (first, mut second) = (skin(), skin());
    dress(&mut second, 3);
    let mut model = None;
    merge(&mut model, first).unwrap();
    merge(&mut model, second).unwrap();
    let model = model.unwrap();
    let worn = model
        .batches
        .iter()
        .map(|batch| model.texture_bindings[batch.binding_index])
        .collect::<Vec<_>>();
    assert_eq!(worn, [1, 2, 1, 3]);
}

#[test]
fn a_guns_parts_move_with_what_it_does() {
    use ge_assets::{
        frontend_script::Key,
        weapon_static::parts::{GunPart, GunScript},
    };
    let part = |mesh, tag, keys: &[(f32, f32)]| GunPart {
        mesh,
        tag,
        slot: mesh as u8,
        parent: None,
        start: 0,
        position: keys
            .iter()
            .map(|&(time, x)| Key {
                time,
                value: [x, 0., 0.],
            })
            .collect(),
        turn: Vec::new(),
        scale: Vec::new(),
    };
    let script = |parts| GunScript {
        frames_per_second: 10.,
        frames: 10,
        parts,
    };
    let mut hanging = part(3, None, &[(0., 1.)]);
    hanging.parent = Some(1);
    let silencer = Some(0x1500_00cd);
    let look = GunLook {
        mesh: 9,
        attachments: 0x8,
        idle: script(vec![part(1, None, &[]), part(2, silencer, &[(0., 5.)])]),
        empty: Some(script(vec![part(1, None, &[(0., -1.)])])),
        // In another order, with a part that only this script has.
        fire: Some(script(vec![
            hanging,
            part(1, None, &[(0., 0.), (10., 10.)]),
        ])),
        reload: None,
        empty_reload: None,
    };
    let gun = |attachments| GunModel {
        look: Some(GunLook {
            attachments,
            ..look.clone()
        }),
        joint: [0.; 3],
        pieces: [1, 2, 3].map(|mesh| ((mesh, 1), 0..0)).into(),
    };
    let x = |gun: &GunModel, grip: &Grip, shots: &guns::Shots| -> Vec<Option<f32>> {
        let places = gun.places(grip, shots).unwrap();
        places.iter().map(|place| place.map(|m| m[12])).collect()
    };
    look.check().unwrap();
    let alone = |parts| {
        let mut gun = gun(0);
        gun.look.as_mut().unwrap().idle = script(parts);
        gun
    };
    // Keys count from when a part appears, here before the script began.
    let mut early = part(1, None, &[(0., 0.), (10., 10.)]);
    early.start = -5;
    // Of two parts that take a slot at once, the last one stays.
    let mut last = part(2, None, &[]);
    last.slot = 1;
    let still = guns::Shots::default();
    let shared = alone(vec![early.clone()]);
    assert_eq!(x(&shared, &HELD, &still), [Some(5.), None, None]);
    last.start = -5;
    let shared = alone(vec![early, last]);
    assert_eq!(x(&shared, &HELD, &still), [None, Some(0.), None]);
    // A damaged script is found before it is drawn.
    let mut circle = part(1, None, &[]);
    circle.parent = Some(1);
    let between = part(1, None, &[(0., 0.), (0.2, f32::NAN), (0.4, 0.), (1., 0.)]);
    for damaged in [circle, part(1, None, &[(0., f32::NAN)]), between] {
        assert!(alone(vec![damaged]).look.unwrap().check().is_err());
    }
    let mut shots = guns::Shots::default();
    assert_eq!(x(&gun(0x8), &HELD, &shots), [Some(0.), Some(5.), None]);
    assert_eq!(x(&gun(0), &HELD, &shots), [Some(0.), None, None]);
    let empty = Grip {
        empty: true,
        shots: 1,
        ..HELD
    };
    shots.step(&empty, 0.5);
    shots.step(&empty, 0.5);
    // Halfway through firing, the hanging part follows the moving one.
    assert_eq!(x(&gun(0), &empty, &shots), [Some(5.), None, Some(6.)]);
    shots.step(&empty, 0.6);
    assert_eq!(x(&gun(0), &empty, &shots), [Some(-1.), None, None]);
}

#[test]
fn a_reload_remembers_that_it_began_empty() {
    let mut shots = guns::Shots::default();
    let reload = |empty| Grip {
        empty,
        reload: Some(0.),
        ..HELD
    };
    shots.step(&reload(true), 0.1);
    shots.step(&reload(false), 0.1);
    assert!(shots.emptied);
    shots.step(&HELD, 0.1);
    shots.step(&reload(false), 0.1);
    assert!(!shots.emptied);
}

#[test]
fn a_gun_just_picked_up_has_not_fired() {
    let mut shots = guns::Shots::default();
    let fired = Grip { shots: 1, ..HELD };
    shots.step(&fired, 0.1);
    shots.step(&fired, 0.1);
    assert_eq!(shots.since, Some(0.1));
    let other = Grip {
        gun: Some(GunId {
            inventory_key: 0x77,
            attachments: 0,
        }),
        ..fired
    };
    shots.step(&other, 0.1);
    assert_eq!(shots.since, None);
}

#[test]
fn a_shot_shows_at_once_in_the_middle_of_a_crouch() {
    let model = model();
    let fired = Grip { shots: 1, ..HELD };
    let step = |animator: &mut Animator, stance, grip, seconds| {
        let corners = animator.step(&model, at(0., 0.), stance, grip, seconds);
        corners.unwrap()[0].position
    };
    let mut settled = Animator::default();
    step(&mut settled, Stance::Crouched, HELD, 9.);
    let mut moving = Animator::default();
    step(&mut moving, Stance::Standing, HELD, 9.);
    step(&mut moving, Stance::Crouched, HELD, 0.01);
    near(
        step(&mut moving, Stance::Crouched, fired, 0.01),
        step(&mut settled, Stance::Crouched, fired, 0.01),
    );
}

#[test]
fn an_enemy_at_ease_walks_whole_and_flinches_when_hit() {
    let mut model = model();
    model.calm = Some([clip(&[[0., 70.]]), clip(&[[7., 80.], [7., 80.]])]);
    model.flinch = Some(clip(&[[0., 90.], [0., 90.]]));
    let height = |animator: &mut Animator, x, stance, grip| {
        for _ in 0..20 {
            animator.step(&model, at(x, 0.), stance, grip, 0.1).unwrap();
        }
        let corner = &animator.step(&model, at(x, 0.), stance, grip, 0.).unwrap()[0];
        corner.position[1] - 5.
    };
    let mut still = Animator::default();
    assert_eq!(height(&mut still, 0., Stance::Calm, HELD).round(), 70.);
    let mut walking = Animator::default();
    for step in 0..40 {
        let place = at(step as f32 * 0.15, 0.);
        walking
            .step(&model, place, Stance::Calm, HELD, 0.1)
            .unwrap();
    }
    let place = at(39. * 0.15, 0.);
    let corner = &walking.step(&model, place, Stance::Calm, HELD, 0.).unwrap()[0];
    // The clip's own 7 units aside are the game's to make.
    near(corner.position, [place.position[0], 85., 1.]);
    let hit = Grip {
        hit: Some(0.1),
        ..HELD
    };
    let mut animator = Animator::default();
    assert_eq!(
        height(&mut animator, 0., Stance::Standing, hit).round(),
        90.
    );
    let long_ago = Grip {
        hit: Some(9.),
        ..HELD
    };
    assert_eq!(
        height(&mut animator, 0., Stance::Standing, long_ago).round(),
        0.
    );
}

#[test]
fn a_definition_names_its_model_skins_and_textures() {
    let mut words = [u32::MAX; 17];
    words[6..13].copy_from_slice(&[0x010a_0028, 1, 2, u32::MAX, 0x0600_0001, 0, u32::MAX]);
    let found = enemy::source(&words).unwrap();
    assert_eq!(found.resource, 0x010a_0028);
    let worn: Vec<_> = found
        .skins
        .iter()
        .map(|dressed| (dressed.skin, dressed.texture))
        .collect();
    assert_eq!(worn, [(1, Some(0x0600_0001)), (2, None)]);
    words[7..10].fill(u32::MAX);
    assert!(enemy::source(&words).is_err());
}
