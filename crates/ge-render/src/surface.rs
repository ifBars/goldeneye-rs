//! Draw state the original derives from mesh and batch flags.
//!
//! Read statically from the SJBE52 revision 0 mesh submitter and its batch
//! loop; see "Surface draw state" in docs/asset-formats.md. Environment maps,
//! fur shells and dynamic lights are not represented here.
use ge_assets::scene::{Batch, Fog, Scene};
use std::collections::BTreeMap;

/// Mesh flags at entity +4.
mod mesh {
    pub const FORCE_DEPTH_WRITE: u32 = 0x8;
    pub const NO_FOG: u32 = 0x10;
    pub const HIDDEN: u32 = 0x400;
    pub const NO_DEPTH_WRITE: u32 = 0x800;
    pub const NO_DEPTH_TEST: u32 = 0x1000;
    /// Drawn with the sorted surfaces, but otherwise like an opaque one.
    pub const SORTED: u32 = 0x2000_0000;
    pub const TRANSLUCENT: u32 = 0x4000_0000;
}
/// Batch flags at batch +4.
mod batch {
    pub const SOFT_ALPHA: u16 = 0x8;
    pub const HIDDEN: u16 = 0x10;
    pub const DOUBLE_SIDED: u16 = 0x40;
}

/// Alpha a cut-out surface must exceed, out of 255.
const CUTOUT_ALPHA: u8 = 185;
const SOFT_ALPHA: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Blend {
    Alpha,
    Add,
    Subtract,
    Multiply,
}

/// What a surface fades to with distance, where the map has fog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FogTarget {
    None,
    Map,
    /// Multiplied layers fade to white, which leaves the target unchanged.
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Surface {
    pub blend: Blend,
    pub fog: FogTarget,
    /// Fragments survive only above this alpha, out of 255.
    pub alpha_above: u8,
    pub cull_back: bool,
    pub depth_test: bool,
    pub depth_write: bool,
}

/// `None` when the original never draws the batch.
pub(crate) fn surface(source: &Batch) -> Option<Surface> {
    let (entity, flags) = (source.entity_flags, source.flags);
    if entity & mesh::HIDDEN != 0 || flags & batch::HIDDEN != 0 {
        return None;
    }
    let translucent = entity & mesh::TRANSLUCENT != 0;
    let blend = match source.transparency >> 8 {
        1 => Blend::Add,
        2 => Blend::Subtract,
        3 => Blend::Multiply,
        _ => Blend::Alpha,
    };
    let soft = translucent || blend != Blend::Alpha || flags & batch::SOFT_ALPHA != 0;
    let fog = match blend {
        _ if entity & mesh::NO_FOG != 0 => FogTarget::None,
        Blend::Alpha => FogTarget::Map,
        Blend::Multiply => FogTarget::White,
        Blend::Add | Blend::Subtract => FogTarget::None,
    };
    Some(Surface {
        blend,
        fog,
        alpha_above: if soft { SOFT_ALPHA } else { CUTOUT_ALPHA },
        cull_back: flags & batch::DOUBLE_SIDED == 0,
        depth_test: entity & mesh::NO_DEPTH_TEST == 0,
        depth_write: entity & mesh::FORCE_DEPTH_WRITE != 0
            || (!translucent && entity & mesh::NO_DEPTH_WRITE == 0),
    })
}

/// Whether the mesh belongs to the list drawn after every opaque mesh.
pub(crate) fn is_sorted(source: &Batch) -> bool {
    source.entity_flags & (mesh::TRANSLUCENT | mesh::SORTED) != 0
}

impl Surface {
    /// Values for the shader's overridable constants.
    pub fn constants(self, fog: Option<Fog>) -> Vec<(&'static str, f64)> {
        let mut constants = vec![("ALPHA_ABOVE", f64::from(self.alpha_above))];
        if let (Some(fog), true) = (fog, self.fog != FogTarget::None) {
            let color = match self.fog {
                FogTarget::White => [255; 3],
                _ => fog.color,
            };
            let [red, green, blue] = color.map(|channel| f64::from(channel) / 255.);
            constants.extend([
                ("FOG_START", f64::from(fog.start)),
                // The original doubles the stored end for this curve.
                ("FOG_RANGE", f64::from(fog.end) * 2. - f64::from(fog.start)),
                ("FOG_RED", red),
                ("FOG_GREEN", green),
                ("FOG_BLUE", blue),
            ]);
        }
        constants
    }

    pub fn blend_state(self) -> wgpu::BlendState {
        use wgpu::{BlendFactor::*, BlendOperation};
        let (src_factor, dst_factor, operation) = match self.blend {
            Blend::Alpha => (SrcAlpha, OneMinusSrcAlpha, BlendOperation::Add),
            Blend::Add => (SrcAlpha, One, BlendOperation::Add),
            Blend::Subtract => (One, One, BlendOperation::ReverseSubtract),
            Blend::Multiply => (Zero, Src, BlendOperation::Add),
        };
        wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation,
            },
            // The window shows color only, so the target stays opaque.
            alpha: wgpu::BlendComponent {
                src_factor: Zero,
                dst_factor: One,
                operation: BlendOperation::Add,
            },
        }
    }
}

/// One mesh instance of the sorted list. Its batches keep their stored order.
pub(crate) struct SortedMesh {
    pub draws: Vec<usize>,
    pub center: [f32; 3],
    pub follows_camera: bool,
    pub priority: i16,
}

impl SortedMesh {
    /// Larger keys draw first. A priority replaces the distance: negative ones
    /// draw before every plain mesh and positive ones after, lowest first.
    fn key(&self, depth_row: [f32; 4], eye: [f32; 3]) -> f32 {
        const PRIORITY_BASE: f32 = 200_000.;
        let priority = f32::from(self.priority);
        match self.priority {
            0 => {
                let [x, y, z] = follow(self.center, self.follows_camera, eye);
                depth_row[0] * x + depth_row[1] * y + depth_row[2] * z + depth_row[3]
            }
            ..0 => PRIORITY_BASE - priority,
            _ => -PRIORITY_BASE - priority,
        }
    }
}

/// Group sorted draws by mesh instance. `draws` pairs each kept draw with the
/// scene batch it came from.
pub(crate) fn sorted_meshes(
    scene: &Scene,
    draws: impl IntoIterator<Item = (usize, usize)>,
) -> Vec<SortedMesh> {
    let mut groups = BTreeMap::<_, (Vec<usize>, Vec<usize>)>::new();
    for (draw, index) in draws {
        let batch = &scene.geometry.batches[index];
        let group = groups
            .entry((batch.placement_index, batch.entity_address))
            .or_default();
        group.0.push(draw);
        group.1.push(index);
    }
    groups
        .into_values()
        .map(|(draws, batches)| {
            let mut bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
            for &index in &batches {
                let batch = &scene.geometry.batches[index];
                let range =
                    batch.first_index as usize..(batch.first_index + batch.index_count) as usize;
                for &vertex in &scene.geometry.indices[range] {
                    let position = scene.geometry.vertices[vertex as usize].position;
                    for axis in 0..3 {
                        bounds[0][axis] = bounds[0][axis].min(position[axis]);
                        bounds[1][axis] = bounds[1][axis].max(position[axis]);
                    }
                }
            }
            let local: [f32; 3] = std::array::from_fn(|i| (bounds[0][i] + bounds[1][i]) * 0.5);
            let first = &scene.geometry.batches[batches[0]];
            let m = &first.model;
            SortedMesh {
                draws,
                center: std::array::from_fn(|i| {
                    m[i] * local[0] + m[4 + i] * local[1] + m[8 + i] * local[2] + m[12 + i]
                }),
                follows_camera: first.follows_camera,
                priority: first.sort_priority,
            }
        })
        .collect()
}

/// A position whose X and Z may be relative to the viewer.
pub(crate) fn follow(position: [f32; 3], follows_camera: bool, eye: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = position;
    if follows_camera {
        [x + eye[0], y, z + eye[2]]
    } else {
        position
    }
}

/// The viewer of a column-major perspective view projection: the point whose
/// clip X, Y and W are all zero. `None` for a matrix without one.
pub(crate) fn eye(matrix: &[f32; 16]) -> Option<[f32; 3]> {
    let rows = [0, 1, 3].map(|r| [matrix[r], matrix[4 + r], matrix[8 + r]]);
    let right = [0, 1, 3].map(|r| -matrix[12 + r]);
    let determinant = |m: [[f32; 3]; 3]| {
        let m = m.map(|row| row.map(f64::from));
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let scale = determinant(rows);
    let point: [f32; 3] = std::array::from_fn(|axis| {
        let mut replaced = rows;
        for (row, value) in replaced.iter_mut().zip(right) {
            row[axis] = value;
        }
        (determinant(replaced) / scale) as f32
    });
    point.iter().all(|v| v.is_finite()).then_some(point)
}

/// Draw order of the sorted list for one column-major view projection.
pub(crate) fn draw_order(meshes: &[SortedMesh], matrix: &[f32; 16]) -> Vec<usize> {
    let row = [matrix[3], matrix[7], matrix[11], matrix[15]];
    let viewer = eye(matrix).unwrap_or_default();
    let mut keyed = meshes
        .iter()
        .map(|mesh| (mesh.key(row, viewer), mesh))
        .collect::<Vec<_>>();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    keyed
        .into_iter()
        .flat_map(|(_, mesh)| mesh.draws.iter().copied())
        .collect()
}

#[cfg(test)]
#[path = "tests/surface.rs"]
mod tests;
