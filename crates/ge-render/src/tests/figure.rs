use super::*;
use crate::{camera::Camera, depth_texture, readback};

fn figure() -> Figure {
    Figure {
        shape: Shape::Player,
        feet: [0.; 3],
        yaw: 0.,
        height: 1.,
        size: [1.; 2],
        color: [1., 0.5, 0.],
    }
}

fn bounds(figure: &Figure, axis: usize) -> [f32; 2] {
    vertices(figure)
        .iter()
        .fold([f32::MAX, f32::MIN], |[low, high], (p, _)| {
            [low.min(p[axis]), high.max(p[axis])]
        })
}

#[test]
fn a_figure_stands_on_its_feet_and_points_its_gun_where_it_faces() {
    let ahead = figure();
    assert_eq!(vertices(&ahead).len(), VERTICES_PER_FIGURE);
    assert_eq!(bounds(&ahead, 1), [0., 1.75]);
    assert_eq!(bounds(&ahead, 2), [-0.13, 0.75]);
    let turned = Figure {
        feet: [5., 1., 2.],
        yaw: std::f32::consts::FRAC_PI_2,
        ..ahead
    };
    assert!((bounds(&turned, 0)[1] - 5.75).abs() < 1e-5);
    assert_eq!(bounds(&turned, 1), [1., 2.75]);
}

#[test]
fn a_gun_lies_on_the_ground() {
    let gun = vertices(&Figure {
        shape: Shape::Gun,
        ..figure()
    });
    assert_eq!(gun.len(), GUN_PARTS.len() * FACES * 6);
    assert!(gun.iter().all(|(p, _)| (0.0..0.2).contains(&p[1])));
}

#[test]
#[ignore = "requires a native graphics adapter; run explicitly on a local graphics host"]
fn each_view_draws_its_own_figures_inside_its_own_half() {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance.request_adapter(&Default::default()).await.unwrap();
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
        let depth = depth_texture(&device, 64, 128).unwrap();
        let (color, depth) = (
            target.create_view(&Default::default()),
            depth.create_view(&Default::default()),
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        // Clear both targets, as the first scene of a frame does.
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
        let mut figures = Figures::new(&device, format);
        let matrix = |x: f32| {
            Camera {
                eye: [x, 1.1, 3.],
                target: [x, 1.1, 0.],
                vertical_fov_degrees: 50.,
                near: 0.1,
                far: 50.,
            }
            .matrix(1.)
            .unwrap()
        };
        // The top view looks at the figure; the bottom view looks past it.
        for (index, x) in [(0, 0.), (1, 20.)] {
            figures
                .update(&queue, index, matrix(x), &[figure()], &[])
                .unwrap();
            let rect = [0, 64 * index as u32, 64, 64];
            figures.encode(&mut encoder, &color, &depth, ViewTarget { index, rect });
        }
        queue.submit(Some(encoder.finish()));
        let image = readback(&device, &queue, &target).unwrap();
        let drawn = |rows: std::ops::Range<usize>| {
            image.pixels[rows.start * 64 * 4..rows.end * 64 * 4]
                .chunks_exact(4)
                .filter(|pixel| pixel[0] > 0)
                .count()
        };
        assert!(drawn(0..64) > 200);
        assert_eq!(drawn(64..128), 0);
        assert!(validation.pop().await.is_none());
    });
}

#[test]
fn a_crouched_figure_is_shorter_and_keeps_its_width() {
    let low = Figure {
        height: 0.6,
        ..figure()
    };
    assert!((bounds(&low, 1)[1] - 1.75 * 0.6).abs() < 1e-5);
    assert_eq!(bounds(&low, 0), bounds(&figure(), 0));
}

#[test]
fn a_block_is_a_cube_around_its_center() {
    let vertices = block_vertices(&Block {
        center: [1., 2., 3.],
        size: 0.5,
        color: [1.; 3],
    });
    for axis in 0..3 {
        let values = vertices.map(|(p, _)| p[axis]);
        let center = [1., 2., 3.][axis];
        assert_eq!(values.into_iter().fold(f32::MAX, f32::min), center - 0.25);
        assert_eq!(values.into_iter().fold(f32::MIN, f32::max), center + 0.25);
    }
}

#[test]
fn a_board_takes_its_size_from_the_figure() {
    let board = Figure {
        shape: Shape::Board,
        feet: [1., 2., 3.],
        height: 1.5,
        size: [0.2, 0.6],
        ..figure()
    };
    let near = |[low, high]: [f32; 2], expected: [f32; 2]| {
        (low - expected[0]).abs() < 1e-5 && (high - expected[1]).abs() < 1e-5
    };
    assert!(near(bounds(&board, 0), [0.9, 1.1]));
    assert!(near(bounds(&board, 1), [2., 3.5]));
    assert!(near(bounds(&board, 2), [2.7, 3.3]));
}
