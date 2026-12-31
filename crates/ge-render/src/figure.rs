//! Plain box figures that show where another player stands or a gun lies. They
//! stand in for the original models, which cannot be drawn yet; nothing here comes from the
//! game's data.
use crate::gpu::{CameraSlots, MAX_VIEWS, ViewTarget};
use anyhow::{Context, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Player,
    Gun,
    /// One metre each way, from the middle of its bottom. `size` scales it.
    Board,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Figure {
    pub shape: Shape,
    /// World position between the feet, or under the gun.
    pub feet: [f32; 3],
    /// Radians; zero faces +Z and a quarter turn faces +X.
    pub yaw: f32,
    /// Height over the standing one, for a crouching player.
    pub height: f32,
    /// Width and thickness over the shape's own.
    pub size: [f32; 2],
    pub color: [f32; 3],
}

/// A plain cube, for grenades and the pieces of a blast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub center: [f32; 3],
    /// Edge length.
    pub size: f32,
    pub color: [f32; 3],
}

/// Box minimum and maximum in metres (x right, y up, z forward) and its
/// brightness.
type Part = ([f32; 3], [f32; 3], f32);

/// Legs, body, arms, head, and a dark visor and gun that show the facing.
const PARTS: [Part; 8] = [
    ([-0.20, 0.00, -0.10], [-0.03, 0.80, 0.10], 0.55),
    ([0.03, 0.00, -0.10], [0.20, 0.80, 0.10], 0.55),
    ([-0.23, 0.80, -0.13], [0.23, 1.42, 0.13], 1.00),
    ([-0.33, 0.85, -0.08], [-0.24, 1.38, 0.08], 0.80),
    ([0.24, 1.12, -0.08], [0.33, 1.38, 0.45], 0.80),
    ([-0.11, 1.45, -0.12], [0.11, 1.75, 0.12], 0.90),
    ([-0.09, 1.58, 0.12], [0.09, 1.66, 0.14], 0.12),
    ([0.25, 1.22, 0.45], [0.32, 1.32, 0.75], 0.12),
];
/// Slide and grip of a gun on the ground, a little larger than life so that it
/// can be seen from a few steps away.
const GUN_PARTS: [Part; 2] = [
    ([-0.04, 0.03, -0.18], [0.04, 0.13, 0.22], 1.0),
    ([-0.17, 0.03, -0.18], [-0.04, 0.10, -0.06], 0.7),
];
const BOARD_PARTS: [Part; 1] = [([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], 1.0)];
const FACES: usize = 6;
const VERTICES_PER_BOX: usize = FACES * 6;
const VERTICES_PER_FIGURE: usize = PARTS.len() * VERTICES_PER_BOX;
const STRIDE: usize = 28;

/// Triangle list in world space: position, then color.
fn vertices(figure: &Figure) -> Vec<([f32; 3], [f32; 4])> {
    let (sin, cos) = figure.yaw.sin_cos();
    let mut out = Vec::with_capacity(VERTICES_PER_FIGURE);
    let parts: &[Part] = match figure.shape {
        Shape::Player => &PARTS,
        Shape::Gun => &GUN_PARTS,
        Shape::Board => &BOARD_PARTS,
    };
    for &(low, high, brightness) in parts {
        let color = figure.color.map(|c| c * brightness);
        out.extend(cuboid(low, high, color).map(|(p, color)| {
            let position = [
                figure.feet[0] + p[0] * figure.size[0] * cos + p[2] * figure.size[1] * sin,
                figure.feet[1] + p[1] * figure.height,
                figure.feet[2] - p[0] * figure.size[0] * sin + p[2] * figure.size[1] * cos,
            ];
            (position, color)
        }));
    }
    out
}

fn block_vertices(block: &Block) -> [([f32; 3], [f32; 4]); VERTICES_PER_BOX] {
    let half = block.size * 0.5;
    cuboid(
        block.center.map(|c| c - half),
        block.center.map(|c| c + half),
        block.color,
    )
}

/// The twelve triangles of an axis-aligned box.
fn cuboid(
    low: [f32; 3],
    high: [f32; 3],
    color: [f32; 3],
) -> [([f32; 3], [f32; 4]); VERTICES_PER_BOX] {
    const CORNERS: [[usize; 2]; 6] = [[0, 0], [1, 0], [1, 1], [0, 0], [1, 1], [0, 1]];
    std::array::from_fn(|index| {
        let (face, corner) = (index / 6, index % 6);
        let axis = face / 2;
        let ends = [low, high];
        // Tops read brighter than sides, so the shape is legible without
        // lighting.
        let shade = [0.8, 1.0, 0.65][axis];
        let [r, g, b] = color.map(|c| c * shade);
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let [s, t] = CORNERS[corner];
        let mut p = [0.; 3];
        p[axis] = ends[face % 2][axis];
        p[u] = ends[s][u];
        p[v] = ends[t][v];
        (p, [r, g, b, 1.])
    })
}

struct Slot {
    vertices: wgpu::Buffer,
    count: u32,
}

/// Guns drawn in one view besides the players.
pub const MAX_GUNS: usize = 16;
/// Target boards drawn in one view.
pub const MAX_BOARDS: usize = 16;

/// Draws one figure per other view, the guns on the ground and some blocks over scenes already encoded into
/// the same targets.
pub struct Figures {
    pipeline: wgpu::RenderPipeline,
    cameras: CameraSlots,
    slots: Vec<Slot>,
}

impl Figures {
    const CAPACITY: usize = MAX_VIEWS + MAX_GUNS + MAX_BOARDS;
    /// More blocks than this are not drawn.
    pub const BLOCKS: usize = 128;

    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Stand-in player figure"),
            source: wgpu::ShaderSource::Wgsl(include_str!("figure.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Stand-in player figure"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let cameras = CameraSlots::new(device, &pipeline.get_bind_group_layout(0));
        let slots = (0..MAX_VIEWS)
            .map(|_| Slot {
                vertices: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Stand-in player vertices"),
                    size: ((Self::CAPACITY * VERTICES_PER_FIGURE + Self::BLOCKS * VERTICES_PER_BOX)
                        * STRIDE) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                count: 0,
            })
            .collect();
        Self {
            pipeline,
            cameras,
            slots,
        }
    }

    /// What one view sees this frame.
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        view: usize,
        matrix: [f32; 16],
        figures: &[Figure],
        blocks: &[Block],
    ) -> Result<()> {
        self.cameras.write(queue, view, matrix)?;
        let slot = self
            .slots
            .get_mut(view)
            .context("view index is out of range")?;
        let mut bytes = Vec::new();
        let figures = figures.iter().take(Self::CAPACITY).flat_map(vertices);
        let blocks = blocks.iter().take(Self::BLOCKS).flat_map(block_vertices);
        for (position, color) in figures.chain(blocks) {
            for value in position.into_iter().chain(color) {
                bytes.extend(value.to_ne_bytes());
            }
        }
        slot.count = u32::try_from(bytes.len() / STRIDE)?;
        if !bytes.is_empty() {
            queue.write_buffer(&slot.vertices, 0, &bytes);
        }
        Ok(())
    }

    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        view: ViewTarget,
    ) {
        let slot = &self.slots[view.index];
        if slot.count == 0 {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Stand-in player figures"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        view.restrict(&mut pass);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, self.cameras.group(view.index), &[]);
        pass.set_vertex_buffer(0, slot.vertices.slice(..));
        pass.draw(0..slot.count, 0..1);
    }
}

#[cfg(test)]
#[path = "tests/figure.rs"]
mod tests;
