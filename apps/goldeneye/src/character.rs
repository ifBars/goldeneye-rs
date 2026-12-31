//! Skinned models for the live game: loading a mesh with its clips, and
//! posing it on the CPU for `GpuScene::update_vertices`.
mod arms;
mod drawn;
mod player;

use anyhow::{Context, Result, ensure};
pub use arms::{Arms, ArmsMotion, Grip};
pub use drawn::{DrawnArms, DrawnPlayers};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    scene::{Geometry, Scene, Vertex},
    skeletal_animation::Animation,
    skin::{self, Skin, parts::Influence},
};
use ge_core::animation::{
    frame,
    skeleton::{self, BoneInput, LocalPose, Skeleton},
    skinning::{self, BoneMatrix},
};
use ge_render::MaterialImage;
pub use player::{Animator, Model, Placement, Stance};
use std::collections::{BTreeMap, BTreeSet};

pub const MAXIMUM_BONES: usize = 128;
const MAXIMUM_FRAMES: u16 = 1024;

/// A clip decoded to local bone poses, one list per frame.
#[derive(Debug, Clone)]
pub struct Clip {
    pub frames_per_second: f32,
    pub frames: Vec<Vec<LocalPose>>,
}

impl Clip {
    /// The time between the first and the last frame.
    fn seconds(&self) -> f32 {
        (self.frames.len() - 1) as f32 / self.frames_per_second
    }

    /// The pose at `seconds`, between its two nearest frames. A looping clip
    /// repeats its first frame as its last; any other holds its last.
    fn at(&self, seconds: f32, looping: bool) -> Vec<LocalPose> {
        let last = self.frames.len() - 1;
        let position = seconds * self.frames_per_second;
        let position = if looping && last > 0 {
            position.rem_euclid(last as f32)
        } else {
            position.clamp(0., last as f32)
        };
        let first = (position as usize).min(last);
        blend(
            &self.frames[first],
            &self.frames[(first + 1).min(last)],
            position - first as f32,
        )
    }
}

fn blend(from: &[LocalPose], to: &[LocalPose], amount: f32) -> Vec<LocalPose> {
    let mix = |a: [u32; 4], b: [u32; 4], sign: f32| -> [f32; 4] {
        std::array::from_fn(|i| {
            f32::from_bits(a[i]) * (1. - amount) + f32::from_bits(b[i]) * sign * amount
        })
    };
    from.iter()
        .zip(to)
        .map(|(a, b)| {
            let (qa, qb) = (a.quaternion_bits, b.quaternion_bits);
            let dot: f32 = (0..4)
                .map(|i| f32::from_bits(qa[i]) * f32::from_bits(qb[i]))
                .sum();
            // A quaternion and its negative turn the same way: take the near one.
            let turn = mix(qa, qb, if dot < 0. { -1. } else { 1. });
            let length = turn.iter().map(|v| v * v).sum::<f32>().sqrt();
            LocalPose {
                translation_bits: mix(a.translation_bits, b.translation_bits, 1.).map(f32::to_bits),
                quaternion_bits: if length > 0. {
                    turn.map(|v| (v / length).to_bits())
                } else {
                    qa
                },
            }
        })
        .collect()
}

/// A skinned mesh, what it carries, and the skeleton that moves both.
pub struct Rig {
    /// All parts in the bind pose.
    pub scene: Scene,
    influences: Vec<Influence>,
    pub materials: BTreeMap<usize, MaterialImage>,
    skeleton: Skeleton,
    joints: Vec<[f32; 3]>,
    /// Where the carried mesh's corners begin.
    carried: usize,
}

/// A rigid mesh carried by a tagged bone.
#[derive(Debug, Clone, Copy)]
struct Carried {
    resource: u32,
    entity: u32,
    tag: u32,
}

const PISTOL: Carried = Carried {
    resource: 0x0109_000f,
    entity: 0x0200_016e,
    tag: 0x70,
};

impl Rig {
    fn load(assets: &mut GameAssets, edb: &Edb, skin: &Skin, carried: Carried) -> Result<Self> {
        let joints = skin.bind_joints(edb, MAXIMUM_BONES)?;
        let mut geometry = None;
        let mut influences = Vec::new();
        for part in edb.skin_parts(skin, Default::default())? {
            let mesh = edb.skinned_mesh(&part)?;
            influences.extend(mesh.influences);
            join(&mut geometry, mesh.geometry)?;
        }
        let mut geometry = geometry.context("skin has no parts")?;
        let mut materials = materials(assets, edb, &geometry)?;

        let bone = skin
            .find_tag(edb, carried.tag, 4096)?
            .context("skin has no bone for its weapon")?
            .bone_index;
        let joint = *joints
            .get(usize::from(bone))
            .context("weapon bone is outside the skeleton")?;
        let guns = assets.load_edb(&format!("0x{:08x}", carried.resource))?;
        let entity = guns
            .entity_reference_index(carried.entity)?
            .context("carried weapon is absent")?;
        let mut weapon = guns.entity_geometry_at(entity)?;
        let first_binding = geometry.texture_bindings.len();
        let first_carried = geometry.vertices.len();
        materials.extend(
            self::materials(assets, &guns, &weapon)?
                .into_iter()
                .map(|(binding, image)| (binding + first_binding, image)),
        );
        carry(
            &mut weapon,
            &mut influences,
            u8::try_from(bone)?,
            joint,
            first_binding,
        );
        geometry
            .texture_bindings
            .append(&mut weapon.texture_bindings);
        let mut target = Some(geometry);
        join(&mut target, weapon)?;
        let mut geometry = target.context("skin geometry was lost")?;

        ensure!(
            geometry.vertices.len() == influences.len(),
            "skin corners and influences differ"
        );
        for vertex in &mut geometry.vertices {
            brighten(&mut vertex.color);
        }
        Ok(Self {
            scene: scene(geometry),
            influences,
            materials,
            skeleton: skeleton(skin, &bind_locals(edb, skin)?)?,
            joints,
            carried: first_carried,
        })
    }

    fn palette(&self, locals: &[LocalPose]) -> Result<Vec<BoneMatrix>> {
        let mut skeleton = self.skeleton.clone();
        skeleton.commit_local_pose(locals, None, MAXIMUM_BONES)?;
        skinning::palette(&skeleton, &self.joints)
    }

    /// The posed corners, each moved on from model space by `place`.
    fn corners(
        &self,
        palette: &[BoneMatrix],
        place: impl Fn([f32; 3]) -> [f32; 3],
    ) -> Result<Vec<Vertex>> {
        self.scene
            .geometry
            .vertices
            .iter()
            .zip(&self.influences)
            .map(|(vertex, influence)| {
                let position = skinning::position(
                    palette,
                    influence.bones,
                    influence.weights(),
                    vertex.position,
                )?;
                Ok(Vertex {
                    position: place(position),
                    ..*vertex
                })
            })
            .collect()
    }
}

/// Bind a rigid mesh to one bone. The mesh sits in the bone's own space, and
/// bind-pose positions are in the model's, so the joint moves it over.
fn carry(
    mesh: &mut Geometry,
    influences: &mut Vec<Influence>,
    bone: u8,
    joint: [f32; 3],
    first_binding: usize,
) {
    for vertex in &mut mesh.vertices {
        for (value, offset) in vertex.position.iter_mut().zip(joint) {
            *value += offset;
        }
        influences.push(Influence {
            bones: [bone, bone],
            weights_raw: [0x2000, 0],
        });
    }
    for batch in &mut mesh.batches {
        batch.binding_index += first_binding;
    }
    mesh.bounds = bounds(mesh);
}

/// The original lights its models; unlit, their vertex colors are very dark.
/// Doubling them is a stand-in for that light.
fn brighten(color: &mut [u8; 4]) {
    for channel in &mut color[..3] {
        *channel = channel.saturating_mul(2);
    }
}

fn load_clip(edb: &Edb, skin: &Skin, owner: &Edb, reference: u32) -> Result<Clip> {
    let load = || -> Result<Clip> {
        let clip = animation(owner, reference)?;
        let header = clip.header();
        ensure!(
            (1..=MAXIMUM_FRAMES).contains(&header.frame_count) && header.frames_per_second > 0,
            "animation has {} frames at {} per second",
            header.frame_count,
            header.frames_per_second
        );
        let bind = bind_locals(edb, skin)?;
        let frames = (0..u32::from(header.frame_count))
            .map(|index| {
                let mut locals = bind.clone();
                sample(owner, &clip, index, &mut locals)?;
                Ok(locals)
            })
            .collect::<Result<_>>()?;
        Ok(Clip {
            frames_per_second: f32::from(header.frames_per_second),
            frames,
        })
    };
    load().with_context(|| format!("animation {reference:#010x}"))
}

pub fn select(edb: &Edb, reference: u32) -> Result<Skin> {
    edb.skin(
        reference,
        skin::Budget {
            skins: 4096,
            bones: MAXIMUM_BONES,
        },
    )?
    .context("skin reference is absent")
}

/// The skin's hierarchy holding its bind pose, or `clip`'s frame when given.
pub fn pose(edb: &Edb, skin: &Skin, clip: Option<(&Edb, u32, u32)>) -> Result<Skeleton> {
    let mut locals = bind_locals(edb, skin)?;
    if let Some((owner, reference, index)) = clip {
        sample(owner, &animation(owner, reference)?, index, &mut locals)?;
    }
    skeleton(skin, &locals)
}

fn bind_locals(edb: &Edb, skin: &Skin) -> Result<Vec<LocalPose>> {
    Ok(skin
        .fallback_translations(edb, MAXIMUM_BONES)?
        .vectors
        .into_iter()
        .map(|translation_bits| LocalPose {
            translation_bits,
            quaternion_bits: [0.0f32, 0.0, 0.0, 1.0].map(f32::to_bits),
        })
        .collect::<Vec<_>>())
}

fn skeleton(skin: &Skin, locals: &[LocalPose]) -> Result<Skeleton> {
    let inputs = skin
        .bones()
        .iter()
        .map(|bone| BoneInput {
            parent: bone.parent_raw,
            range_end: bone.range_raw,
            auxiliary_raw: [bone.word_4_raw, bone.word_6_raw],
        })
        .collect::<Vec<_>>();
    let mut skeleton = Skeleton::initialize(
        &inputs,
        skeleton::Budget {
            bones: MAXIMUM_BONES,
            parent_visits: 4096,
        },
    )?;
    skeleton.commit_local_pose(locals, None, MAXIMUM_BONES)?;
    Ok(skeleton)
}

fn animation(owner: &Edb, reference: u32) -> Result<Animation> {
    owner
        .skeletal_animation(
            reference,
            ge_assets::skeletal_animation::Budget {
                directory_entries: 4096,
                rotation_channels: MAXIMUM_BONES,
                translation_channels: MAXIMUM_BONES,
                auxiliary_channels: 256,
                payload_bytes: 16 << 20,
            },
        )?
        .context("animation reference is absent")
}

fn sample(owner: &Edb, clip: &Animation, index: u32, locals: &mut [LocalPose]) -> Result<()> {
    let header = clip.header();
    ensure!(
        usize::from(header.rotation_channels) == locals.len(),
        "animation has {} bones, the skin {}",
        header.rotation_channels,
        locals.len()
    );
    let decoded = frame::decode(
        clip.compressed_payload(owner)?,
        frame::Layout {
            frame_count: header.frame_count,
            rotation_count: header.rotation_channels,
            translation_mask: header.translation_mask_raw,
            auxiliary_count: header.auxiliary_channels,
        },
        index,
        [u32::MAX; 4],
        frame::Budget {
            scalar_records: 4096,
            keys: 65_536,
            coefficients: 65_536,
        },
    )?;
    for rotation in &decoded.rotations {
        locals[usize::from(rotation.bone_index)].quaternion_bits = rotation.quaternion_bits;
    }
    for translation in &decoded.translations {
        locals[usize::from(translation.bone_index)].translation_bits = translation.translation_bits;
    }
    if decoded.translations.iter().any(|t| t.bone_index == 0) {
        let bias = clip.root_bias_bits(owner)?;
        for (lane, bias) in locals[0].translation_bits.iter_mut().zip(bias) {
            *lane = (f32::from_bits(*lane) + f32::from_bits(bias)).to_bits();
        }
    }
    Ok(())
}

/// The smallest box around a geometry's corners.
pub fn bounds(geometry: &Geometry) -> [[f32; 3]; 2] {
    let mut bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    for vertex in &geometry.vertices {
        for (axis, value) in vertex.position.into_iter().enumerate() {
            bounds[0][axis] = bounds[0][axis].min(value);
            bounds[1][axis] = bounds[1][axis].max(value);
        }
    }
    bounds
}

/// A lone model as a scene without zones or placements.
pub fn scene(geometry: Geometry) -> Scene {
    Scene {
        map_hash: 0,
        zones: Vec::new(),
        placements_not_loaded: 0,
        placements_loaded: 0,
        render_placements: 0,
        navigation_placements: 0,
        nav_meshes: Vec::new(),
        placements: Vec::new(),
        geometry,
    }
}

/// Append one part's geometry to a model's. Every part of a resource shares
/// its texture table.
pub fn join(target: &mut Option<Geometry>, geometry: Geometry) -> Result<()> {
    let Some(target) = target else {
        *target = Some(geometry);
        return Ok(());
    };
    let first_vertex = u32::try_from(target.vertices.len())?;
    let first_index = u32::try_from(target.indices.len())?;
    target.vertices.extend(geometry.vertices);
    target
        .indices
        .extend(geometry.indices.into_iter().map(|i| i + first_vertex));
    target
        .batches
        .extend(geometry.batches.into_iter().map(|mut batch| {
            batch.first_index += first_index;
            batch
        }));
    target.meshes += geometry.meshes;
    for axis in 0..3 {
        target.bounds[0][axis] = target.bounds[0][axis].min(geometry.bounds[0][axis]);
        target.bounds[1][axis] = target.bounds[1][axis].max(geometry.bounds[1][axis]);
    }
    Ok(())
}

/// Textures may live in another EDB; follow them as the texture command does.
pub fn materials(
    assets: &mut GameAssets,
    edb: &Edb,
    geometry: &Geometry,
) -> Result<BTreeMap<usize, MaterialImage>> {
    let used = geometry
        .batches
        .iter()
        .map(|batch| batch.binding_index)
        .collect::<BTreeSet<_>>();
    let mut result = BTreeMap::new();
    for binding in used {
        let mut hash = geometry.texture_bindings[binding];
        let mut external: Option<Edb> = None;
        for _ in 0..16 {
            let info = external.as_ref().unwrap_or(edb).texture_info(hash)?;
            let Some(file) = info.external_file else {
                break;
            };
            hash = *info
                .frames
                .first()
                .context("external texture has no target")?;
            external = Some(assets.load_edb(&format!("0x{file:08x}"))?);
        }
        let tpl = external.as_ref().unwrap_or(edb).texture_tpl(hash, 0)?;
        result.insert(
            binding,
            MaterialImage {
                image: tpl.decode(0, 0)?,
                wrap_s: tpl.images[0].wrap_s,
                wrap_t: tpl.images[0].wrap_t,
            },
        );
    }
    Ok(result)
}

#[cfg(test)]
#[path = "tests/character.rs"]
mod tests;
