//! Skinned models for the live game: loading a character with its clips, and
//! posing it on the CPU for `GpuScene::update_vertices`.
//!
//! Choosing and mixing clips here is a native stand-in. The original selects
//! third-person animation through its script and layer system, which does not
//! run for drawn characters yet.
mod drawn;

use anyhow::{Context, Result, ensure};
pub use drawn::DrawnPlayers;
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    scene::{Geometry, Scene, Vertex},
    skin::{self, Skin, parts::Influence},
};
use ge_core::animation::{
    frame,
    skeleton::{self, BoneInput, LocalPose, Skeleton},
    skinning::{self, BoneMatrix},
};
use ge_render::MaterialImage;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::RangeInclusive,
};

pub const MAXIMUM_BONES: usize = 128;
const MAXIMUM_FRAMES: u16 = 1024;

/// Where a model stands: its position between the feet, and its yaw in
/// radians. Zero faces +Z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub position: [f32; 3],
    pub yaw: f32,
}

/// A clip decoded to one bone palette per frame.
#[derive(Debug, Clone)]
pub struct Clip {
    pub frames_per_second: f32,
    pub frames: Vec<Vec<BoneMatrix>>,
}

impl Clip {
    /// The pose at `seconds`, between its two nearest frames. A looping clip
    /// repeats its first frame as its last; any other holds its last.
    fn at(&self, seconds: f32, looping: bool) -> Vec<BoneMatrix> {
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

fn blend(from: &[BoneMatrix], to: &[BoneMatrix], amount: f32) -> Vec<BoneMatrix> {
    from.iter()
        .zip(to)
        .map(|(a, b)| {
            BoneMatrix(std::array::from_fn(|row| {
                std::array::from_fn(|lane| {
                    a.0[row][lane] + (b.0[row][lane] - a.0[row][lane]) * amount
                })
            }))
        })
        .collect()
}

/// What a character does, and its clip's place in [`Model::clips`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Stand,
    Run,
    Crouch,
    Die,
}

/// What the game says about a drawn character, beyond where it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    Standing,
    Crouched,
    Dead,
}

pub struct Model {
    /// All parts in the bind pose.
    pub scene: Scene,
    influences: Vec<Influence>,
    pub materials: BTreeMap<usize, MaterialImage>,
    /// The source's motions, in order.
    clips: Vec<Clip>,
}

/// One clip, with some bones optionally taken from another.
#[derive(Debug, Clone)]
pub struct Motion {
    animation: u32,
    /// Holds these bones in the first frame of another clip.
    held: Option<(RangeInclusive<usize>, u32)>,
}

/// A rigid mesh carried by a tagged bone.
#[derive(Debug, Clone, Copy)]
pub struct Carried {
    resource: u32,
    entity: u32,
    tag: u32,
}

/// The resources and references that make up an animated model.
#[derive(Debug, Clone, Copy)]
pub struct Source {
    skin_resource: u32,
    skin: u32,
    animation_resource: u32,
    motions: &'static [Motion],
    carried: Carried,
}

const PISTOL: Carried = Carried {
    resource: 0x0109_000f,
    entity: 0x0200_016e,
    tag: 0x70,
};
const PISTOL_STANCE: u32 = 0x0300_01b3;

/// James Bond as the Tutorial dresses him, holding a pistol, with a motion for
/// each [`Action`] in order. The clips were picked by looking at them rendered;
/// which ones the original plays for each weapon and state is not
/// reconstructed. The run was made for a rifle, so the upper body keeps the
/// pistol stance.
pub const PLAYER: Source = Source {
    skin_resource: 0x010a_003e,
    skin: 0x0d00_025d,
    animation_resource: 0x0102_0017,
    motions: &[
        Motion {
            animation: PISTOL_STANCE,
            held: None,
        },
        Motion {
            animation: 0x0300_0165,
            held: Some((2..=26, PISTOL_STANCE)),
        },
        Motion {
            animation: 0x0300_01ed,
            held: None,
        },
        Motion {
            animation: 0x8300_0118,
            held: None,
        },
    ],
    carried: PISTOL,
};

impl Model {
    pub fn load(assets: &mut GameAssets, source: Source) -> Result<Self> {
        let edb = assets.load_edb(&format!("0x{:08x}", source.skin_resource))?;
        let owner = assets.load_edb(&format!("0x{:08x}", source.animation_resource))?;
        let skin = select(&edb, source.skin)?;
        let joints = skin.bind_joints(&edb, MAXIMUM_BONES)?;
        let mut geometry = None;
        let mut influences = Vec::new();
        for part in edb.skin_parts(&skin, Default::default())? {
            let mesh = edb.skinned_mesh(&part)?;
            influences.extend(mesh.influences);
            join(&mut geometry, mesh.geometry)?;
        }
        let mut geometry = geometry.context("character has no parts")?;
        let mut materials = materials(assets, &edb, &geometry)?;

        let carried = source.carried;
        let bone = skin
            .find_tag(&edb, carried.tag, 4096)?
            .context("character has no bone for its weapon")?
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
        let weapon_materials = self::materials(assets, &guns, &weapon)?;
        materials.extend(
            weapon_materials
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
        let mut geometry = target.context("character geometry was lost")?;

        ensure!(
            geometry.vertices.len() == influences.len(),
            "character corners and influences differ"
        );
        for vertex in &mut geometry.vertices {
            brighten(&mut vertex.color);
        }
        let clips = source
            .motions
            .iter()
            .map(|motion| {
                load_clip(&edb, &skin, &joints, &owner, motion)
                    .with_context(|| format!("character animation {:#010x}", motion.animation))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            clips,
            materials,
            scene: scene(geometry),
            influences,
        })
    }

    /// The model's corners in the world.
    fn pose(&self, palette: &[BoneMatrix], placement: Placement) -> Result<Vec<Vertex>> {
        let (sin, cos) = placement.yaw.sin_cos();
        let [px, py, pz] = placement.position;
        self.scene
            .geometry
            .vertices
            .iter()
            .zip(&self.influences)
            .map(|(vertex, influence)| {
                let [x, y, z] = skinning::position(
                    palette,
                    influence.bones,
                    influence.weights(),
                    vertex.position,
                )?;
                Ok(Vertex {
                    position: [px + x * cos + z * sin, py + y, pz - x * sin + z * cos],
                    ..*vertex
                })
            })
            .collect()
    }
}

/// Speed above which a character's legs move, in units per second.
const MOVING_SPEED: f32 = 0.4;
/// Speed at which the running clip's planted foot stays still.
const RUN_CLIP_SPEED: f32 = 3.7;
/// How fast the smoothed velocity follows the real one, per second.
const SMOOTHING: f32 = 12.;
/// Seconds a change of clip takes.
const FADE_SECONDS: f32 = 0.15;
/// A longer gap between two positions than this is a spawn, not a step.
const STEP_LIMIT: f32 = 2.;

/// One drawn character's place in its clips.
#[derive(Debug, Clone)]
pub struct Animator {
    action: Action,
    seconds: f32,
    /// The pose a change of clip fades from, and the seconds since it began.
    fade: Option<(Vec<BoneMatrix>, f32)>,
    last: Option<[f32; 3]>,
    /// Ground velocity in the world, smoothed because a view can be drawn more
    /// often than players move.
    velocity: [f32; 2],
}

impl Default for Animator {
    fn default() -> Self {
        Self {
            action: Action::Stand,
            seconds: 0.,
            fade: None,
            last: None,
            velocity: [0.; 2],
        }
    }
}

impl Animator {
    /// Advance by `seconds` to `placement` and return the model's corners.
    pub fn step(
        &mut self,
        model: &Model,
        placement: Placement,
        stance: Stance,
        seconds: f32,
    ) -> Result<Vec<Vertex>> {
        if seconds > 0. {
            let [x, _, z] = placement.position;
            let last = self.last.replace(placement.position);
            let moved = last.map_or([0.; 2], |last| [x - last[0], z - last[2]]);
            if moved[0].hypot(moved[1]) > STEP_LIMIT {
                self.velocity = [0.; 2];
            } else {
                let follow = (seconds * SMOOTHING).min(1.);
                for (velocity, moved) in self.velocity.iter_mut().zip(moved) {
                    *velocity += (moved / seconds - *velocity) * follow;
                }
            }
            let speed = self.velocity[0].hypot(self.velocity[1]);
            let action = match stance {
                Stance::Dead => Action::Die,
                Stance::Crouched => Action::Crouch,
                Stance::Standing if speed > MOVING_SPEED => Action::Run,
                Stance::Standing => Action::Stand,
            };
            if action != self.action {
                self.fade = Some((self.palette(model), 0.));
                self.action = action;
                self.seconds = 0.;
            }
            // Feet follow the ground: slower steps when slow, reversed steps
            // when walking backwards.
            self.seconds += seconds
                * if action == Action::Run {
                    let (sin, cos) = placement.yaw.sin_cos();
                    let ahead = self.velocity[0] * sin + self.velocity[1] * cos;
                    let backwards = ahead < -0.5 * speed;
                    speed / RUN_CLIP_SPEED * if backwards { -1. } else { 1. }
                } else {
                    1.
                };
            self.fade = self
                .fade
                .take()
                .map(|(from, time)| (from, time + seconds))
                .filter(|(_, time)| *time < FADE_SECONDS);
        }
        model.pose(&self.palette(model), placement)
    }

    fn palette(&self, model: &Model) -> Vec<BoneMatrix> {
        let palette =
            model.clips[self.action as usize].at(self.seconds, self.action != Action::Die);
        match &self.fade {
            Some((from, time)) => blend(from, &palette, time / FADE_SECONDS),
            None => palette,
        }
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

fn load_clip(
    edb: &Edb,
    skin: &Skin,
    joints: &[[f32; 3]],
    owner: &Edb,
    motion: &Motion,
) -> Result<Clip> {
    let reference = motion.animation;
    let header = animation(owner, reference)?.header().clone();
    ensure!(
        (1..=MAXIMUM_FRAMES).contains(&header.frame_count) && header.frames_per_second > 0,
        "animation has {} frames at {} per second",
        header.frame_count,
        header.frames_per_second
    );
    let held = motion
        .held
        .as_ref()
        .map(|(bones, animation)| {
            let mut locals = bind_locals(edb, skin)?;
            sample(owner, *animation, 0, &mut locals)?;
            ensure!(*bones.end() < locals.len(), "held bones are out of range");
            Ok((bones.clone(), locals))
        })
        .transpose()?;
    let frames = (0..u32::from(header.frame_count))
        .map(|index| {
            let mut locals = bind_locals(edb, skin)?;
            sample(owner, reference, index, &mut locals)?;
            if let Some((bones, from)) = &held {
                locals[bones.clone()].copy_from_slice(&from[bones.clone()]);
            }
            skinning::palette(&skeleton(skin, &locals)?, joints)
        })
        .collect::<Result<_>>()?;
    Ok(Clip {
        frames_per_second: f32::from(header.frames_per_second),
        frames,
    })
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
        sample(owner, reference, index, &mut locals)?;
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

fn animation(owner: &Edb, reference: u32) -> Result<ge_assets::skeletal_animation::Animation> {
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

fn sample(owner: &Edb, reference: u32, index: u32, locals: &mut [LocalPose]) -> Result<()> {
    let clip = animation(owner, reference)?;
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
