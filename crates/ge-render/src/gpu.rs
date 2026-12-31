//! Persistent GPU resources shared by offscreen capture and native presentation.
use super::*;
use crate::surface::{self, SortedMesh, Surface};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct SceneStats {
    pub vertices: usize,
    pub triangles: usize,
    pub draws: usize,
    pub textures: usize,
    pub model_groups: usize,
    pub unique_triangles: usize,
}
/// Views one frame can draw a scene from.
pub const MAX_VIEWS: usize = 2;

/// One view of a frame that shares its color and depth targets with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewTarget {
    /// Selects the matrix uploaded for this view.
    pub index: usize,
    /// Target pixels: x, y, width, height.
    pub rect: [u32; 4],
}

/// What a draw wipes first. Clearing covers the whole target, not just a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clear {
    Nothing,
    /// Draws over what is there, whatever its depth.
    Depth,
    ColorAndDepth,
}

impl ViewTarget {
    pub(crate) fn restrict(self, pass: &mut wgpu::RenderPass<'_>) {
        let [x, y, width, height] = self.rect;
        pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0., 1.);
        pass.set_scissor_rect(x, y, width, height);
    }
}

/// One camera uniform per view. Writes to one buffer inside a submission
/// would all resolve to the last matrix.
pub(crate) struct CameraSlots(Vec<(wgpu::Buffer, wgpu::BindGroup)>);

impl CameraSlots {
    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        Self(
            (0..MAX_VIEWS)
                .map(|_| {
                    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Camera view projection"),
                        contents: &[0; 64],
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    });
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("Camera"),
                        layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: buffer.as_entire_binding(),
                        }],
                    });
                    (buffer, group)
                })
                .collect(),
        )
    }

    pub fn write(&self, queue: &wgpu::Queue, view: usize, matrix: [f32; 16]) -> Result<()> {
        ensure!(
            matrix.iter().all(|v| v.is_finite()),
            "non-finite view projection"
        );
        let (buffer, _) = self.0.get(view).context("view index is out of range")?;
        let bytes = matrix
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect::<Vec<_>>();
        queue.write_buffer(buffer, 0, &bytes);
        Ok(())
    }

    pub fn group(&self, view: usize) -> &wgpu::BindGroup {
        &self.0[view].1
    }
}

struct Material {
    /// One group per texture frame.
    frames: Vec<wgpu::BindGroup>,
    shown: AtomicUsize,
    offset: wgpu::Buffer,
    scroll: [f32; 2],
    frames_per_second: f32,
}

impl Material {
    fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        material: &MaterialImage,
    ) -> Result<Self> {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wrap(material.wrap_s)?,
            address_mode_v: wrap(material.wrap_t)?,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let offset = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Texture scroll"),
            contents: &[0; 16],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let frames = std::iter::once(&material.image)
            .chain(&material.motion.later_frames)
            .map(|image| {
                let view = texture(device, queue, image).create_view(&Default::default());
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Map material"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: offset.as_entire_binding(),
                        },
                    ],
                })
            })
            .collect();
        Ok(Self {
            frames,
            shown: AtomicUsize::new(0),
            offset,
            scroll: material.motion.scroll,
            frames_per_second: material.motion.frames_per_second,
        })
    }

    fn advance(&self, queue: &wgpu::Queue, seconds: f64) {
        if self.scroll != [0.; 2] {
            let [x, y] = scrolled(self.scroll, seconds);
            let bytes = [x, y, 0., 0.].map(f32::to_ne_bytes).concat();
            queue.write_buffer(&self.offset, 0, &bytes);
        }
        let frame = shown_frame(self.frames_per_second, self.frames.len(), seconds);
        self.shown.store(frame, Ordering::Relaxed);
    }

    fn group(&self) -> &wgpu::BindGroup {
        &self.frames[self.shown.load(Ordering::Relaxed)]
    }
}

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, image: &RgbaImage) -> wgpu::Texture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("User-supplied decoded TPL"),
        size: wgpu::Extent3d {
            width: image.width,
            height: image.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Decoded asset bytes are RGBA regardless of the presentation format.
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &image.pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(image.width * 4),
            rows_per_image: Some(image.height),
        },
        texture.size(),
    );
    texture
}

/// A model whose X and Z are relative to each view's camera.
struct Follower {
    model: [f32; 16],
    /// One uniform per view, like [`CameraSlots`].
    buffers: Vec<wgpu::Buffer>,
}

struct Draw {
    indices: std::ops::Range<u32>,
    material: usize,
    model: usize,
    pipeline: usize,
    /// Its batch's `placement_index`.
    placement: Option<usize>,
}

/// Which placements of a scene are drawn now, by `placement_index`.
pub type Switches = std::sync::Arc<[std::sync::atomic::AtomicBool]>;

pub struct GpuScene {
    pipelines: Vec<wgpu::RenderPipeline>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    cameras: CameraSlots,
    /// One group per model, or one per view for a model that follows the camera.
    model_groups: Vec<Vec<wgpu::BindGroup>>,
    followers: Vec<Follower>,
    materials: BTreeMap<usize, Material>,
    /// Textures move with the time since the upload.
    started: Instant,
    /// Drawn in stored order, before every sorted mesh.
    opaque: Vec<usize>,
    sorted: Vec<SortedMesh>,
    /// The matrix last uploaded for each view, for ordering sorted meshes.
    views: Mutex<[[f32; 16]; MAX_VIEWS]>,
    draws: Vec<Draw>,
    switches: Option<Switches>,
    pub stats: SceneStats,
}
/// Position, UV and normalized color, matching the pipeline's 36-byte stride.
fn vertex_bytes(vertices: &[ge_assets::scene::Vertex]) -> Vec<u8> {
    vertices
        .iter()
        .flat_map(|v| {
            v.position
                .into_iter()
                .chain(v.uv)
                .chain(v.color.map(|c| c as f32 / 255.0))
        })
        .flat_map(f32::to_ne_bytes)
        .collect()
}

impl GpuScene {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        materials: &BTreeMap<usize, MaterialImage>,
        format: wgpu::TextureFormat,
    ) -> Result<Self> {
        validate(scene, materials, 1, 1)?;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Independent unlit preview"),
            source: wgpu::ShaderSource::Wgsl(include_str!("preview.wgsl").into()),
        });
        let layouts = BindLayouts::new(device);
        let mut pipeline_lookup = BTreeMap::<Surface, usize>::new();
        let mut pipelines = Vec::new();
        for surface in scene.geometry.batches.iter().filter_map(surface::surface) {
            pipeline_lookup.entry(surface).or_insert_with(|| {
                pipelines.push(surface_pipeline(
                    device,
                    &layouts,
                    &shader,
                    format,
                    surface,
                    scene.fog(),
                ));
                pipelines.len() - 1
            });
        }
        let vertex_bytes = vertex_bytes(&scene.geometry.vertices);
        let index_bytes = scene
            .geometry
            .indices
            .iter()
            .flat_map(|i| i.to_ne_bytes())
            .collect::<Vec<_>>();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Map vertices"),
            contents: &vertex_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Map triangle indices"),
            contents: &index_bytes,
            usage: wgpu::BufferUsages::INDEX,
        });
        let mut model_lookup = BTreeMap::new();
        let mut model_groups = Vec::new();
        let mut followers = Vec::new();
        let mut batch_models = Vec::new();
        for batch in &scene.geometry.batches {
            let key = (batch.model.map(f32::to_bits), batch.follows_camera);
            let group_index = if let Some(&index) = model_lookup.get(&key) {
                index
            } else {
                let copies = if batch.follows_camera { MAX_VIEWS } else { 1 };
                let buffers = (0..copies)
                    .map(|_| {
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("Model matrix"),
                            contents: &matrix_bytes(&batch.model),
                            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                        })
                    })
                    .collect::<Vec<_>>();
                let group = buffers
                    .iter()
                    .map(|uniform| {
                        device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("Model transform"),
                            layout: &layouts.model,
                            entries: &[wgpu::BindGroupEntry {
                                binding: 0,
                                resource: uniform.as_entire_binding(),
                            }],
                        })
                    })
                    .collect::<Vec<_>>();
                if batch.follows_camera {
                    followers.push(Follower {
                        model: batch.model,
                        buffers,
                    });
                }
                let index = model_groups.len();
                model_groups.push(group);
                model_lookup.insert(key, index);
                index
            };
            batch_models.push(group_index);
        }
        let mut groups = BTreeMap::new();
        for (&binding, material) in materials {
            groups.insert(
                binding,
                Material::upload(device, queue, &layouts.material, material)?,
            );
        }

        let cameras = CameraSlots::new(device, &layouts.camera);
        let mut draws = Vec::new();
        let mut opaque = Vec::new();
        let mut sorted = Vec::new();
        for (index, batch) in scene.geometry.batches.iter().enumerate() {
            let Some(surface) = surface::surface(batch) else {
                continue;
            };
            if surface::is_sorted(batch) {
                sorted.push((draws.len(), index));
            } else {
                opaque.push(draws.len());
            }
            draws.push(Draw {
                indices: batch.first_index..batch.first_index + batch.index_count,
                material: batch.binding_index,
                model: batch_models[index],
                pipeline: pipeline_lookup[&surface],
                placement: batch.placement_index,
            });
        }
        let sorted = surface::sorted_meshes(scene, sorted);
        let stats = SceneStats {
            vertices: scene.geometry.vertices.len(),
            triangles: scene.triangle_count(),
            draws: draws.len(),
            textures: materials.len(),
            model_groups: model_groups.len(),
            unique_triangles: scene.geometry.indices.len() / 3,
        };
        Ok(Self {
            pipelines,
            vertices,
            indices,
            cameras,
            model_groups,
            followers,
            materials: groups,
            started: Instant::now(),
            opaque,
            sorted,
            views: Mutex::new([[0.; 16]; MAX_VIEWS]),
            draws,
            switches: None,
            stats,
        })
    }
    /// Draws a placement only while its switch is on. The map's own meshes,
    /// which belong to no placement, are always drawn.
    pub fn switched(mut self, switches: Switches) -> Self {
        self.switches = Some(switches);
        self
    }
    fn draws_now(&self, draw: &Draw) -> bool {
        let Some((switches, placement)) = self.switches.as_ref().zip(draw.placement) else {
            return true;
        };
        let switch = switches.get(placement);
        switch.is_some_and(|switch| switch.load(std::sync::atomic::Ordering::Relaxed))
    }
    pub fn update_camera(&self, queue: &wgpu::Queue, camera: Camera, aspect: f32) -> Result<()> {
        self.update_view_projection(queue, camera.matrix(aspect)?)
    }
    /// Upload a caller-built column-major `projection * view` matrix (for
    /// example `ge_core::camera::column_major_view_projection`). This only
    /// replaces the camera uniform; it establishes no gameplay readiness.
    pub fn update_view_projection(&self, queue: &wgpu::Queue, matrix: [f32; 16]) -> Result<()> {
        self.update_view(queue, 0, matrix)
    }
    /// [`Self::update_view_projection`] for one view of a split frame.
    pub fn update_view(&self, queue: &wgpu::Queue, view: usize, matrix: [f32; 16]) -> Result<()> {
        self.cameras.write(queue, view, matrix)?;
        self.views
            .lock()
            .map_err(|_| anyhow::anyhow!("view matrices are poisoned"))?[view] = matrix;
        // Every view of a frame shows the same moment.
        if view == 0 {
            let seconds = self.started.elapsed().as_secs_f64();
            for material in self.materials.values() {
                material.advance(queue, seconds);
            }
        }
        if !self.followers.is_empty() {
            let eye = surface::eye(&matrix).context("view projection has no viewer")?;
            for follower in &self.followers {
                let mut model = follower.model;
                let position = [model[12], model[13], model[14]];
                model[12..15].copy_from_slice(&surface::follow(position, true, eye));
                queue.write_buffer(&follower.buffers[view], 0, &matrix_bytes(&model));
            }
        }
        Ok(())
    }
    /// Replace every vertex of a posed model. Indices, draws and materials
    /// stay as uploaded; the caller owns the pose.
    pub fn update_vertices(
        &self,
        queue: &wgpu::Queue,
        vertices: &[ge_assets::scene::Vertex],
    ) -> Result<()> {
        ensure!(
            vertices.len() == self.stats.vertices,
            "posed vertex count differs from the uploaded scene"
        );
        ensure!(
            vertices
                .iter()
                .all(|v| v.position.iter().chain(&v.uv).all(|f| f.is_finite())),
            "non-finite posed vertex"
        );
        queue.write_buffer(&self.vertices, 0, &vertex_bytes(vertices));
        Ok(())
    }
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) {
        self.encode_pass(encoder, color, depth, Clear::ColorAndDepth, None);
    }

    /// Append another static map to the same color/depth targets. The first
    /// scene must have been encoded with [`Self::encode`] in this command
    /// buffer so both attachments contain initialized values.
    pub fn encode_continuation(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) {
        self.encode_pass(encoder, color, depth, Clear::Nothing, None);
    }

    /// Draw into one rectangle of the targets. `clear` clears all of both
    /// targets, so only the first encode of a frame sets it.
    pub fn encode_view(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        clear: Clear,
        view: ViewTarget,
    ) {
        self.encode_pass(encoder, color, depth, clear, Some(view));
    }

    fn encode_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        clear: Clear,
        view: Option<ViewTarget>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Map inspection"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if clear == Clear::ColorAndDepth {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: BACKGROUND[0] as f64 / 255.,
                            g: BACKGROUND[1] as f64 / 255.,
                            b: BACKGROUND[2] as f64 / 255.,
                            a: 1.,
                        })
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: if clear != Clear::Nothing {
                        wgpu::LoadOp::Clear(1.)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some(view) = view {
            view.restrict(&mut pass);
        }
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let index = view.map_or(0, |view| view.index);
        pass.set_bind_group(0, self.cameras.group(index), &[]);
        let matrix = self
            .views
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)[index];
        let sorted = surface::draw_order(&self.sorted, &matrix);
        let mut current = None;
        for draw in self.opaque.iter().chain(&sorted) {
            let draw = &self.draws[*draw];
            if !self.draws_now(draw) {
                continue;
            }
            if current != Some(draw.pipeline) {
                pass.set_pipeline(&self.pipelines[draw.pipeline]);
                current = Some(draw.pipeline);
            }
            pass.set_bind_group(1, self.materials[&draw.material].group(), &[]);
            let groups = &self.model_groups[draw.model];
            pass.set_bind_group(2, groups.get(index).unwrap_or(&groups[0]), &[]);
            pass.draw_indexed(draw.indices.clone(), 0, 0..1);
        }
    }
}

fn matrix_bytes(matrix: &[f32; 16]) -> Vec<u8> {
    matrix.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

/// Shared by every surface pipeline, so one bind group fits all of them.
struct BindLayouts {
    camera: wgpu::BindGroupLayout,
    material: wgpu::BindGroupLayout,
    model: wgpu::BindGroupLayout,
}

impl BindLayouts {
    fn new(device: &wgpu::Device) -> Self {
        let uniform = |label| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            })
        };
        let material = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Map material"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        Self {
            camera: uniform("Camera"),
            material,
            model: uniform("Model transform"),
        }
    }
}

fn surface_pipeline(
    device: &wgpu::Device,
    layouts: &BindLayouts,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    surface: Surface,
    fog: Option<ge_assets::scene::Fog>,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Map surface"),
        bind_group_layouts: &[
            Some(&layouts.camera),
            Some(&layouts.material),
            Some(&layouts.model),
        ],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Map surface"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 36,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x4],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &surface.constants(fog),
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(surface.blend_state()),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            // GX fronts are clockwise on screen.
            front_face: wgpu::FrontFace::Cw,
            cull_mode: surface.cull_back.then_some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(surface.depth_write),
            // Layered batches repeat the same corners, so equal depth passes.
            depth_compare: Some(if surface.depth_test {
                wgpu::CompareFunction::LessEqual
            } else {
                wgpu::CompareFunction::Always
            }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

pub fn depth_texture(device: &wgpu::Device, width: u32, height: u32) -> Result<wgpu::Texture> {
    ensure!(
        width > 0
            && height > 0
            && width <= device.limits().max_texture_dimension_2d
            && height <= device.limits().max_texture_dimension_2d,
        "invalid depth extent"
    );
    Ok(device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Map depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    }))
}
