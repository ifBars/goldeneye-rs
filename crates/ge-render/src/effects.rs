//! Draws particles and flashes, which change shape every frame. The caller
//! builds their triangles in the world, already sorted.
use crate::{
    MaterialImage, ViewTarget,
    gpu::{BindLayouts, CameraSlots, Material, surface_pipeline, vertex_bytes},
    surface::{self, FogTarget, Surface},
};
use anyhow::{Context, Result, ensure};
use ge_assets::{scene::Vertex, transform::IDENTITY};
use wgpu::util::DeviceExt;

/// How an effect's color meets what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    Alpha,
    Add,
    Subtract,
}

const BLENDS: [(Blend, surface::Blend); 3] = [
    (Blend::Alpha, surface::Blend::Alpha),
    (Blend::Add, surface::Blend::Add),
    (Blend::Subtract, surface::Blend::Subtract),
];

/// A run of triangles that look alike, three corners each.
#[derive(Debug, Clone)]
pub struct EffectBatch {
    /// A place in the images given to [`Effects::new`].
    pub image: usize,
    pub blend: Blend,
    pub corners: Vec<Vertex>,
}

/// Effects test depth but do not write it, show both sides and take no fog.
pub struct Effects {
    pipelines: Vec<wgpu::RenderPipeline>,
    cameras: CameraSlots,
    materials: Vec<Material>,
    model: wgpu::BindGroup,
}

impl Effects {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        images: &[MaterialImage],
        format: wgpu::TextureFormat,
    ) -> Result<Self> {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Effects"),
            source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        let layouts = BindLayouts::new(device);
        let pipelines = BLENDS
            .iter()
            .map(|&(_, blend)| {
                let surface = Surface {
                    blend,
                    fog: FogTarget::None,
                    alpha_above: 2,
                    cull_back: false,
                    depth_test: true,
                    depth_write: false,
                };
                surface_pipeline(device, &layouts, &shader, format, surface, None)
            })
            .collect();
        let identity = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Effect model"),
            contents: &IDENTITY
                .iter()
                .flat_map(|v| v.to_ne_bytes())
                .collect::<Vec<_>>(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        Ok(Self {
            pipelines,
            cameras: CameraSlots::new(device, &layouts.camera),
            materials: images
                .iter()
                .map(|image| Material::upload(device, queue, &layouts.material, image))
                .collect::<Result<_>>()?,
            model: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Effect model"),
                layout: &layouts.model,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: identity.as_entire_binding(),
                }],
            }),
        })
    }

    /// Draw over one view of targets that already hold the world. `matrix` is
    /// the view's; every call for a view in one frame must pass the same.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        matrix: [f32; 16],
        view: ViewTarget,
        batches: &[EffectBatch],
    ) -> Result<()> {
        if batches.iter().all(|batch| batch.corners.is_empty()) {
            return Ok(());
        }
        self.cameras.write(queue, view.index, matrix)?;
        let mut bytes = Vec::new();
        for batch in batches {
            ensure!(
                batch.corners.len().is_multiple_of(3)
                    && batch.corners.iter().all(|v| v
                        .position
                        .iter()
                        .chain(&v.uv)
                        .all(|f| f.is_finite())),
                "invalid effect triangles"
            );
            bytes.extend(vertex_bytes(&batch.corners));
        }
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Effect vertices"),
            contents: &bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let load = wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Store,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Effects"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: load,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        view.restrict(&mut pass);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_bind_group(0, self.cameras.group(view.index), &[]);
        pass.set_bind_group(2, &self.model, &[]);
        let mut first = 0;
        for batch in batches {
            let last = first + u32::try_from(batch.corners.len())?;
            let pipeline = BLENDS
                .iter()
                .position(|(blend, _)| *blend == batch.blend)
                .context("effect blend has no pipeline")?;
            pass.set_pipeline(&self.pipelines[pipeline]);
            let material = self
                .materials
                .get(batch.image)
                .context("effect image is out of range")?;
            pass.set_bind_group(1, material.group(), &[]);
            pass.draw(first..last, 0..1);
            first = last;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/effects.rs"]
mod tests;
