//! Skinned models for the live game: loading a mesh with its clips, and
//! posing it on the CPU for `GpuScene::update_vertices`.
mod arms;
mod drawn;
mod drawn_effects;
mod effects;
mod gun_model;
mod guns;
mod player;

use anyhow::{Context, Result, ensure};
pub use arms::{Arms, ArmsMotion};
pub use drawn::{DrawnArms, DrawnPlayers, Hands};
pub use drawn_effects::{DrawnEffects, Side, Sight};
pub use effects::EffectLibrary;
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    scene::{Geometry, Scene, Vertex},
    skeletal_animation::{Animation, Sections},
    skin::{self, Skin, parts::Influence},
};
use ge_core::{
    animation::{
        frame,
        skeleton::{self, BoneInput, LocalPose, Skeleton},
        skinning::{self, BoneMatrix},
    },
    effects::Frame,
};
use ge_render::MaterialImage;
use gun_model::{GunLook, GunModel};
pub use guns::{Grip, GunFiles};
pub use player::{Animator, Model, Placement, Stance};
use std::collections::{BTreeMap, BTreeSet};

/// One skin of a model, and the texture it wears instead of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DressedSkin {
    pub skin: u32,
    pub texture: Option<u32>,
}

/// Where a skinned model is stored. Its skins are drawn together and share
/// one skeleton.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinSource {
    pub resource: u32,
    pub skins: Vec<DressedSkin>,
}

impl SkinSource {
    pub fn plain(resource: u32, skin: u32) -> Self {
        Self {
            resource,
            skins: vec![DressedSkin {
                skin,
                texture: None,
            }],
        }
    }
}

/// Who a player is: what others see, and what they see of themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSource {
    pub body: SkinSource,
    pub arms: SkinSource,
}

impl CharacterSource {
    /// Two of the original's multiplayer characters: Davis, then Jones.
    pub fn match_defaults() -> [Self; 2] {
        [0x0d00_025d, 0x0d00_029a].map(|skin| Self {
            body: SkinSource::plain(0x010a_003e, skin),
            arms: SkinSource::plain(0x010a_0034, ARMS_SKIN),
        })
    }

    /// James Bond, as the Tutorial dresses him.
    pub fn tutorial() -> Self {
        Self {
            body: SkinSource::plain(0x010a_0053, 0x0d00_016e),
            arms: SkinSource::plain(0x010a_0050, ARMS_SKIN),
        }
    }
}

/// Every first-person arms file names its skin so.
const ARMS_SKIN: u32 = 0x0d00_016f;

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

/// A short mix from the pose a change of clip began with.
#[derive(Debug, Clone, Default)]
struct Fade {
    from: Option<(Vec<LocalPose>, f32)>,
}

impl Fade {
    fn begin(&mut self, from: Vec<LocalPose>) {
        self.from = Some((from, 0.));
    }

    fn step(&mut self, seconds: f32, length: f32) {
        self.from = self
            .from
            .take()
            .map(|(from, time)| (from, time + seconds))
            .filter(|(_, time)| *time < length);
    }

    fn mix(&self, locals: Vec<LocalPose>, length: f32) -> Vec<LocalPose> {
        match &self.from {
            Some((from, time)) => blend(from, &locals, time / length),
            None => locals,
        }
    }
}

/// A player's velocity over the ground, smoothed because a view can be drawn
/// more often than players move.
#[derive(Debug, Clone, Copy, Default)]
struct Ground {
    last: Option<[f32; 3]>,
    velocity: [f32; 2],
}

/// How fast the smoothed velocity follows the real one, per second.
const SMOOTHING: f32 = 12.;
/// A longer gap between two positions than this is a spawn, not a step.
const STEP_LIMIT: f32 = 2.;

impl Ground {
    fn follow(&mut self, position: [f32; 3], seconds: f32) {
        let last = self.last.replace(position).unwrap_or(position);
        let moved = [position[0] - last[0], position[2] - last[2]];
        if moved[0].hypot(moved[1]) > STEP_LIMIT {
            self.velocity = [0.; 2];
            return;
        }
        let follow = (seconds * SMOOTHING).min(1.);
        for (velocity, moved) in self.velocity.iter_mut().zip(moved) {
            *velocity += (moved / seconds - *velocity) * follow;
        }
    }

    fn speed(&self) -> f32 {
        self.velocity[0].hypot(self.velocity[1])
    }
}

/// A skinned mesh, what it carries, and the skeleton that moves both.
pub struct Rig {
    /// All parts in the bind pose.
    pub scene: Scene,
    influences: Vec<Influence>,
    pub materials: BTreeMap<usize, MaterialImage>,
    skeleton: Skeleton,
    joints: Vec<[f32; 3]>,
    /// What the hand holds, on corners after the skin's.
    gun: GunModel,
}

/// The file with every gun's parts, and the tag of the bone that holds one.
const GUNS: u32 = 0x0109_000f;
const GUN_TAG: u32 = 0x70;

impl Rig {
    /// `gun` goes in the skin's hand; its parts are in `guns`.
    fn load(
        assets: &mut GameAssets,
        edb: &Edb,
        skins: &[(Skin, Option<u32>)],
        guns: &Edb,
        gun: GunLook,
    ) -> Result<Self> {
        let (skin, _) = skins.first().context("model has no skins")?;
        let joints = skin.bind_joints(edb, MAXIMUM_BONES)?;
        let mut geometry = None;
        let mut influences = Vec::new();
        for (skin, texture) in skins {
            ensure!(
                skin.bind_joints(edb, MAXIMUM_BONES)?.len() == joints.len(),
                "the model's skins have different skeletons"
            );
            let mut own = None;
            for part in edb.skin_parts(skin, Default::default())? {
                let mesh = edb.skinned_mesh(&part)?;
                influences.extend(mesh.influences);
                join(&mut own, mesh.geometry)?;
            }
            let mut own = own.context("skin has no parts")?;
            if let Some(texture) = *texture {
                if edb.texture_info(texture).is_ok() {
                    dress(&mut own, texture);
                } else {
                    eprintln!("replacement texture {texture:#010x} is absent; keeping the skin's");
                }
            }
            merge(&mut geometry, own)?;
        }
        let mut geometry = geometry.context("model has no parts")?;
        let mut materials = materials(assets, edb, &geometry)?;

        let bone = skin
            .find_tag(edb, GUN_TAG, 4096)?
            .context("skin has no bone for its weapon")?
            .bone_index;
        let joint = *joints
            .get(usize::from(bone))
            .context("weapon bone is outside the skeleton")?;
        let (mut gun, mut weapon, images) = GunModel::load(assets, guns, gun, joint)?;
        let first_vertex = geometry.vertices.len();
        gun.bone = u8::try_from(bone)?;
        for (_, corners) in &mut gun.pieces {
            corners.start += first_vertex;
            corners.end += first_vertex;
        }
        let first_binding = geometry.texture_bindings.len();
        materials.extend(
            images
                .into_iter()
                .map(|(binding, image)| (binding + first_binding, image)),
        );
        carry(
            &mut weapon,
            &mut influences,
            u8::try_from(bone)?,
            first_binding,
        );
        geometry
            .texture_bindings
            .append(&mut weapon.texture_bindings);
        let mut target = Some(geometry);
        join(&mut target, weapon)?;
        let geometry = target.context("skin geometry was lost")?;

        ensure!(
            geometry.vertices.len() == influences.len(),
            "skin corners and influences differ"
        );
        Ok(Self {
            scene: scene(geometry),
            influences,
            materials,
            skeleton: skeleton(skin, &bind_locals(edb, skin)?)?,
            joints,
            gun,
        })
    }

    fn palette(&self, locals: &[LocalPose]) -> Result<Vec<BoneMatrix>> {
        let mut skeleton = self.skeleton.clone();
        skeleton.commit_local_pose(locals, None, MAXIMUM_BONES)?;
        skinning::palette(&skeleton, &self.joints)
    }

    /// The posed corners, each moved on from model space by `place`. `gun` is
    /// where the gun's parts are, from [`GunModel::places`].
    fn corners(
        &self,
        palette: &[BoneMatrix],
        gun: &[Option<[f32; 16]>],
        place: impl Fn([f32; 3]) -> [f32; 3],
    ) -> Result<Vec<Vertex>> {
        let mut corners = self.scene.geometry.vertices.clone();
        for ((_, range), matrix) in self.gun.pieces.iter().zip(gun) {
            let part = corners
                .get_mut(range.clone())
                .context("gun part is outside the model")?;
            for vertex in part {
                // Bind-pose positions are in the model's space. A hidden part
                // shrinks to a point, which draws nothing.
                let own = matrix.map_or([0.; 3], |m| Frame::from_matrix(&m).point(vertex.position));
                vertex.position = std::array::from_fn(|i| own[i] + self.gun.joint[i]);
            }
        }
        for (vertex, influence) in corners.iter_mut().zip(&self.influences) {
            vertex.position = place(skinning::position(
                palette,
                influence.bones,
                influence.weights(),
                vertex.position,
            )?);
        }
        Ok(corners)
    }
}

impl Rig {
    /// Where shots leave the gun, with the gun's own directions. The other
    /// arguments are those of [`Rig::corners`].
    fn muzzle(
        &self,
        palette: &[BoneMatrix],
        gun: &[Option<[f32; 16]>],
        place: impl Fn([f32; 3]) -> [f32; 3],
    ) -> Option<Frame> {
        let (piece, point) = self.gun.muzzle?;
        let matrix = (*gun.get(piece)?)?;
        let bone = palette.get(usize::from(self.gun.bone))?;
        let point = Frame::from_matrix(&matrix).point(point);
        let world = |offset: [f32; 3]| {
            place(bone.point(std::array::from_fn(|i| {
                point[i] + offset[i] + self.gun.joint[i]
            })))
        };
        let origin = world([0.; 3]);
        let axes = std::array::from_fn(|axis| {
            let end = world(std::array::from_fn(|i| if i == axis { 1. } else { 0. }));
            std::array::from_fn(|i| end[i] - origin[i])
        });
        Some(Frame { axes, origin })
    }
}

/// Change a skin's main texture: the one on the part with the most corners.
/// Smaller ones, such as those on goggles, stay. The rule was read off renders
/// of the disc's characters, not from the original's code.
fn dress(geometry: &mut Geometry, texture: u32) {
    let main = geometry
        .batches
        .iter()
        .max_by_key(|batch| batch.index_count)
        .map(|batch| batch.binding_index);
    if let Some(binding) = main {
        geometry.texture_bindings[binding] = texture;
    }
}

/// Add a skin that has its own texture table.
fn merge(target: &mut Option<Geometry>, mut geometry: Geometry) -> Result<()> {
    if let Some(target) = target {
        let first = target.texture_bindings.len();
        for batch in &mut geometry.batches {
            batch.binding_index += first;
        }
        target
            .texture_bindings
            .append(&mut geometry.texture_bindings);
    }
    join(target, geometry)
}

/// Bind a rigid mesh to one bone.
fn carry(mesh: &mut Geometry, influences: &mut Vec<Influence>, bone: u8, first_binding: usize) {
    influences.extend(mesh.vertices.iter().map(|_| Influence {
        bones: [bone, bone],
        weights_raw: [0x2000, 0],
    }));
    for batch in &mut mesh.batches {
        batch.binding_index += first_binding;
    }
}

fn finite(pose: &LocalPose) -> bool {
    pose.translation_bits
        .iter()
        .chain(&pose.quaternion_bits)
        .all(|&bits| f32::from_bits(bits).is_finite())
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
                ensure!(
                    locals.iter().all(finite),
                    "frame {index} has a value that is not a number"
                );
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

/// All of a model's skins, each with its replacement texture.
fn select_all(edb: &Edb, source: &SkinSource) -> Result<Vec<(Skin, Option<u32>)>> {
    source
        .skins
        .iter()
        .map(|dressed| Ok((select(edb, dressed.skin)?, dressed.texture)))
        .collect()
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
        .skeletal_animation_in(
            reference,
            Sections::Any,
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
        sky_instances: 0,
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
        let owner = external.as_ref().unwrap_or(edb);
        result.insert(binding, MaterialImage::read(owner, hash)?);
    }
    Ok(result)
}

#[cfg(test)]
#[path = "tests/character.rs"]
mod tests;
