use super::*;
use crate::{depth_texture, readback};
use ge_assets::tpl::RgbaImage;

fn corner(position: [f32; 3], color: [u8; 4]) -> Vertex {
    Vertex {
        position,
        uv: [0.5; 2],
        color,
        color_index: 0,
        position_index: 0,
        normal_index: 0,
        packed_normal_raw: 0,
    }
}

/// A triangle over the whole view at one depth.
fn cover(blend: Blend, depth: f32, color: [u8; 4]) -> EffectBatch {
    EffectBatch {
        image: 0,
        blend,
        corners: [[-1., -1.], [3., -1.], [-1., 3.]]
            .map(|[x, y]| corner([x, y, depth], color))
            .into(),
    }
}

async fn drawn(batches: &[EffectBatch]) -> Vec<[u8; 4]> {
    let instance = wgpu::Instance::default();
    let adapter = instance.request_adapter(&Default::default()).await.unwrap();
    let (device, queue) = adapter.request_device(&Default::default()).await.unwrap();
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 64,
            height: 32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = depth_texture(&device, 64, 32).unwrap();
    let targets = [&target, &depth].map(|t| t.create_view(&Default::default()));
    let mut encoder = device.create_command_encoder(&Default::default());
    // A dark world at half depth.
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &targets[0],
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: 40. / 255.,
                    g: 40. / 255.,
                    b: 40. / 255.,
                    a: 1.,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &targets[1],
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.5),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    let white = MaterialImage {
        image: RgbaImage {
            width: 1,
            height: 1,
            pixels: vec![255; 4],
        },
        wrap_s: 0,
        wrap_t: 0,
        motion: Default::default(),
    };
    let effects = Effects::new(&device, &queue, &[white], format).unwrap();
    let left = ViewTarget {
        index: 0,
        rect: [0, 0, 32, 32],
    };
    effects
        .encode(
            &device,
            &queue,
            &mut encoder,
            [&targets[0], &targets[1]],
            IDENTITY,
            left,
            batches,
        )
        .unwrap();
    queue.submit(Some(encoder.finish()));
    let image = readback(&device, &queue, &target).unwrap();
    assert!(validation.pop().await.is_none());
    // The middle of each half.
    [16, 48]
        .map(|x| {
            let at = (16 * 64 + x) * 4;
            image.pixels[at..at + 4].try_into().unwrap()
        })
        .into()
}

#[test]
#[ignore = "requires a native GPU"]
fn effects_blend_in_front_of_the_world_and_inside_their_view() {
    pollster::block_on(async {
        const DARK: [u8; 4] = [40, 40, 40, 255];
        let full = [64, 0, 0, 255];
        for (blend, red) in [(Blend::Alpha, 128), (Blend::Add, 168), (Blend::Subtract, 0)] {
            let seen = drawn(&[cover(blend, 0.2, full)]).await;
            assert_eq!(seen[0][0], red, "{blend:?}");
            assert_eq!(seen[1], DARK);
        }
        assert_eq!(drawn(&[cover(Blend::Add, 0.8, full)]).await[0], DARK);
        // Batches draw in order, and leave the depth alone.
        let both = [cover(Blend::Alpha, 0.2, full), cover(Blend::Add, 0.4, full)];
        assert_eq!(drawn(&both).await[0][0], 255);
        assert_eq!(drawn(&[]).await[0], DARK);
    });
}
