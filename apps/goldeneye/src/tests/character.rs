use super::*;
use ge_assets::skin::parts::Influence;

/// A palette of one bone that only lifts the model.
fn lifted(height: f32) -> Vec<BoneMatrix> {
    vec![BoneMatrix([
        [1., 0., 0., 0.],
        [0., 1., 0., height],
        [0., 0., 1., 0.],
    ])]
}

/// One corner a unit ahead of the root. Each action's clip lifts it
/// to its own height: from 0, 10, 20 and 30.
fn model() -> Model {
    let clip = |heights: &[f32]| Clip {
        frames_per_second: 2.,
        frames: heights.iter().map(|&height| lifted(height)).collect(),
    };
    Model {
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
            bones: [0, 0],
            weights_raw: [0x2000, 0],
        }],
        materials: BTreeMap::new(),
        clips: vec![
            clip(&[0., 1., 0.]),
            clip(&[10.]),
            clip(&[20.]),
            clip(&[30., 31.]),
        ],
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
        .step(&model(), at(3., quarter), Stance::Standing, 0.)
        .unwrap()[0]
        .position;
    near(corner, [4., 5., 0.]);
}

#[test]
fn clips_blend_between_frames_and_wrap_or_hold_at_the_end() {
    let clip = &model().clips[0];
    let height = |seconds, looping| clip.at(seconds, looping)[0].0[1][3];
    assert_eq!(height(0.25, true), 0.5);
    assert_eq!(height(0.5, true), 1.);
    assert_eq!(height(0.75, true), 0.5);
    assert_eq!(height(1., true), 0.);
    assert_eq!(height(-0.25, true), 0.5);
    let fall = &model().clips[3];
    assert_eq!(fall.at(9., false)[0].0[1][3], 31.);
}

#[test]
fn moving_runs_and_stopping_or_spawning_stands() {
    let model = model();
    let mut animator = Animator::default();
    let dt = 1. / 60.;
    let mut x = 0.;
    for _ in 0..60 {
        x += 3. * dt;
        animator
            .step(&model, at(x, 0.), Stance::Standing, dt)
            .unwrap();
        // A second view of the same frame changes nothing.
        animator
            .step(&model, at(x, 0.), Stance::Standing, 0.)
            .unwrap();
    }
    assert_eq!(animator.action, Action::Run);
    let corner = animator
        .step(&model, at(x, 0.), Stance::Standing, 0.)
        .unwrap()[0]
        .position;
    near(corner, [x, 15., 1.]);
    for _ in 0..60 {
        animator
            .step(&model, at(x, 0.), Stance::Standing, dt)
            .unwrap();
    }
    assert_eq!(animator.action, Action::Stand);
    animator
        .step(&model, at(x + 50., 0.), Stance::Standing, dt)
        .unwrap();
    assert_eq!(animator.action, Action::Stand);
}

#[test]
fn a_dead_character_falls_once_and_stays_down() {
    let model = model();
    let mut animator = Animator::default();
    let mut height = 0.;
    for _ in 0..120 {
        height = animator
            .step(&model, at(0., 0.), Stance::Dead, 1. / 60.)
            .unwrap()[0]
            .position[1];
    }
    assert_eq!(height, 36.);
}

/// The one-corner model as a 2 by 2 red square, with clips that stand still.
fn square() -> Model {
    let mut model = model();
    let corner = model.scene.geometry.vertices.remove(0);
    let corners = [[-1., 0.], [1., 0.], [1., 2.], [-1., 2.]];
    model.scene.geometry.vertices = corners
        .map(|[x, y]| Vertex {
            position: [x, y, 0.],
            ..corner
        })
        .into();
    model.scene.geometry.indices = vec![0, 1, 2, 0, 2, 3];
    model.influences = vec![model.influences[0]; 4];
    model.scene.geometry.texture_bindings = vec![7];
    model.scene.geometry.batches = vec![ge_assets::scene::Batch {
        model: std::array::from_fn(|i| if i % 5 == 0 { 1. } else { 0. }),
        placement_index: None,
        entity_address: 0,
        entity_flags: 0,
        index_format_raw: 0,
        binding_index: 0,
        raw_binding_index: 0,
        flags: 0,
        transparency: 0,
        declared_triangles: 2,
        unknown_words: [0; 5],
        first_index: 0,
        index_count: 6,
    }];
    model.materials.insert(
        0,
        MaterialImage {
            image: ge_assets::tpl::RgbaImage {
                width: 1,
                height: 1,
                pixels: vec![255, 0, 0, 255],
            },
            wrap_s: 0,
            wrap_t: 0,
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
            DrawnPlayers::upload(&device, &queue, Box::new(square()), format, 2).unwrap();
        // The second player stands 40 units away, so each view finds only the
        // player it looks at.
        for (player, x) in [(0, 0.), (1, 40.)] {
            let placement = Placement {
                position: [x, 0., 0.],
                yaw: 0.,
            };
            drawn
                .update(&queue, player, Some((placement, Stance::Standing)), 0.)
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
        drawn.update(&queue, 1, None, 1.).unwrap();
        assert!(drawn.players[1].present);
        let mut unseen =
            DrawnPlayers::upload(&device, &queue, Box::new(square()), format, 1).unwrap();
        unseen.update(&queue, 0, None, 1.).unwrap();
        assert!(!unseen.players[0].present);
        assert!(validation.pop().await.is_none());
    });
}

#[test]
fn a_carried_mesh_follows_its_bone_and_keeps_its_own_textures() {
    let mut mesh = square().scene.geometry;
    let mut influences = Vec::new();
    carry(&mut mesh, &mut influences, 1, [0., 1., 0.], 5);
    assert_eq!(mesh.batches[0].binding_index, 5);
    // The bone lies on its side: its own x axis points up, from (2, 3, 0).
    let joint = BoneMatrix([[0., -1., 0., 3.], [1., 0., 0., 3.], [0., 0., 1., 0.]]);
    let palette = [lifted(0.)[0], joint];
    let vertex = &mesh.vertices[1];
    let posed = skinning::position(
        &palette,
        influences[1].bones,
        influences[1].weights(),
        vertex.position,
    )
    .unwrap();
    near(posed, [2., 4., 0.]);
}

#[test]
fn brightening_doubles_color_but_not_alpha() {
    let mut color = [100, 200, 0, 100];
    brighten(&mut color);
    assert_eq!(color, [200, 255, 0, 100]);
}
