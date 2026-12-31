//! One scheduled camera update (0x8025d590) on the retained player: the eye
//! producer through the player's view cache, the reconstructed camera rules,
//! then the commit into the render view and the camera item. The first-person
//! skeleton is read with whatever pose it currently holds.
use super::{super::Owned, camera::Camera, view::RenderView};
use anyhow::{Context, Result, ensure};
use ge_core::{
    animation::{
        aim_rotation::{FIRST_PERSON_AIM_TAG, rotate_about_model_axis},
        frame::Precision,
        rotation::euler_order4_matrix,
        skeleton::{LocalPose, Skeleton},
        transform::{self, ActorBoneCache},
    },
    camera::{
        CacheRead, CameraBone, CameraFrame, CameraFrameInputs, EyeInputs, EyeProduction,
        EyeUnresolved, ItemTransform, OwnerItemPose, PROXIMITY_SOURCE_COUNT, PlayerCameraSource,
        PlayerViewCache, PostBlendHook, ViewBob, ViewCacheSlot, ViewOverride, produce_eye,
        read_view_cache, root_item_matrix, update_camera_frame,
    },
    mission::{
        player::{constructor::PendingReset, identity::ItemId, item::Item, world::World},
        source_rng::{self, SourceRngOwner},
    },
};

/// Bone tag 0x80137cf0 asks 0x80339ae0 for.
const CAMERA_TAG: u32 = 0x0e00_0028;

/// What one update reached, for evidence.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Update {
    pub frame: CameraFrame,
    /// The eye producer ran during this update.
    pub produced: bool,
    /// The camera bone's index, when the producer ran and resolved one.
    pub camera_bone: Option<u16>,
}

fn word(value: Option<u32>, what: &'static str) -> Result<f32> {
    value.map(f32::from_bits).context(what)
}

/// The eye producer's bone: component 0x01020016 on the item, its skeleton, the
/// tag binding and the matrix from a freshly invalidated actor cache.
fn camera_bone(player: &Owned, world: &World, item: ItemId) -> Result<(CameraBone, Option<u16>)> {
    let bones = match view_bones(player, world, item)? {
        Ok(bones) => bones,
        Err(missing) => return Ok((missing, None)),
    };
    let index = u16::try_from(bones.camera)?;
    Ok((bones.camera_bone(aim_angles(&player.reset)?)?, Some(index)))
}

/// The posed first-person skeleton with the two bones a view reads.
pub(in crate::game::player) struct ViewBones<'a> {
    pub skeleton: &'a Skeleton,
    pub camera: usize,
    pub aim: Option<usize>,
}

impl ViewBones<'_> {
    pub fn camera_bone(&self, aim: [f32; 2]) -> Result<CameraBone> {
        let aimed;
        let mut skeleton = self.skeleton;
        if aim != [0.0; 2]
            && let Some(index) = self.aim
        {
            aimed = aimed_skeleton(skeleton, index, aim)?;
            skeleton = &aimed;
        }
        Ok(CameraBone::Resolved {
            full_bits: model_bone(skeleton, self.camera)?.full_bits,
        })
    }
}

/// `Err` holds what the source's bone lookup would report instead.
pub(in crate::game::player) fn view_bones<'a>(
    player: &'a Owned,
    world: &World,
    item: ItemId,
) -> Result<std::result::Result<ViewBones<'a>, CameraBone>> {
    let Some(first_person) = player.components.preparation.first_person() else {
        return Ok(Err(CameraBone::ComponentAbsent));
    };
    let animator = first_person.animator();
    if !world
        .item(item)?
        .components()
        .contains(&animator.identity().id())
    {
        return Ok(Err(CameraBone::ComponentAbsent));
    }
    let Some(runtime) = animator.skeleton() else {
        return Ok(Err(CameraBone::SkeletonAbsent));
    };
    let primary = runtime.primary();
    let skin = player
        .components
        .first_person
        .skin_source
        .as_ref()
        .context("first-person skin file owner is absent")?;
    ensure!(
        skin.file() == primary.file,
        "first-person skeleton skin belongs to another file"
    );
    let Some(tag) = skin.skin_tag(primary.reference, CAMERA_TAG)? else {
        return Ok(Err(CameraBone::TagUnresolved));
    };
    let aim = skin
        .skin_tag(primary.reference, FIRST_PERSON_AIM_TAG)?
        .map(|tag| usize::from(tag.bone_index));
    Ok(Ok(ViewBones {
        skeleton: runtime.skeleton(),
        camera: usize::from(tag.bone_index),
        aim,
    }))
}

/// Player +0xc60 (yaw) and +0xc5c (pitch), the aim offsets `800f86b0` turns
/// the first-person aim bone by.
pub(in crate::game::player) fn aim_angles(reset: &PendingReset) -> Result<[f32; 2]> {
    let angle = |offset| word(reset.word(offset), "player aim offset is unknown");
    Ok([angle(0xc60)?, angle(0xc5c)?])
}

fn model_bone(skeleton: &Skeleton, index: usize) -> Result<transform::RequestedBone> {
    let mut cache = ActorBoneCache::fresh(skeleton.bones().len(), 128)?;
    cache.camera_bone(
        skeleton,
        index,
        &vec![Precision::ExactBranch; skeleton.bones().len()],
        transform::Budget { parent_visits: 128 },
    )
}

/// A copy of the posed skeleton with the aim rotations, model +Y then +X,
/// appended to the aim bone. The source mutates the committed locals before
/// the eye read; the next pose evaluation overwrites them, so a copy keeps a
/// latched pose from accumulating turns.
fn aimed_skeleton(skeleton: &Skeleton, index: usize, [yaw, pitch]: [f32; 2]) -> Result<Skeleton> {
    let model = model_bone(skeleton, index)?.full_bits;
    let mut locals: Vec<LocalPose> = skeleton
        .bones()
        .iter()
        .map(|bone| LocalPose {
            translation_bits: bone.local_translation_bits(),
            quaternion_bits: bone.local_quaternion_bits(),
        })
        .collect();
    let local = locals.get_mut(index).context("aim bone is out of range")?;
    for (axis, angle) in [([0.0, 1.0, 0.0], yaw), ([1.0, 0.0, 0.0], pitch)] {
        if angle != 0.0 {
            local.quaternion_bits =
                rotate_about_model_axis(local.quaternion_bits, &model, axis, angle)?;
        }
    }
    let mut aimed = skeleton.clone();
    let count = locals.len();
    aimed.commit_local_pose(&locals, None, count)?;
    Ok(aimed)
}

/// Player +0x99c and +0xeb0..+0xecc with the initialized globals.
fn view_bob(reset: &PendingReset) -> Result<ViewBob> {
    let field = |offset| word(reset.word(offset), "player view bob field is unknown");
    let mut bob = ViewBob::initial_globals();
    bob.scale = field(0x99c)?;
    bob.horizontal = field(0xeb0)?;
    bob.vertical = field(0xeb4)?;
    bob.gain = field(0xeb8)?;
    bob.phase = field(0xebc)?;
    bob.gain_scale = field(0xec0)?;
    bob.dip_active = reset.byte(0xec8).context("player dip byte is unknown")? != 0;
    bob.dip_phase = field(0xecc)?;
    Ok(bob)
}

fn cached_view(player: &Owned) -> Result<ViewCacheSlot> {
    let computed = player
        .base
        .byte(0x5b0)
        .context("player view cache byte is unknown")?
        != 0;
    let vector = |base: u16| -> Result<[f32; 3]> {
        let mut out = [0.0; 3];
        for (offset, lane) in (base..).step_by(4).zip(&mut out) {
            *lane = word(player.base.word(offset), "player view cache is unknown")?;
        }
        Ok(out)
    };
    Ok(ViewCacheSlot {
        computed,
        cache: PlayerViewCache {
            eye: vector(0x5b4)?,
            target: vector(0x5c4)?,
            up: vector(0x5d4)?,
        },
    })
}

/// 0x80137cf0 for the player whose item and reset fields these are.
pub(in crate::game::player) fn produce(
    owner: &Item,
    reset: &PendingReset,
    bone: CameraBone,
) -> Result<EyeProduction> {
    let pose = OwnerItemPose {
        position: owner.position_bits().map(f32::from_bits),
        rotation: owner.rotation_bits().map(f32::from_bits),
    };
    let owner_world = root_item_matrix(&ItemTransform {
        flags: owner.byte_8c(),
        rotation_order: owner
            .rotation_mode_93()
            .context("player item Euler order is unknown")?,
        rotation: pose.rotation,
        scale: owner.scale_bits().map(f32::from_bits),
        position: pose.position,
    })?;
    let first_person = reset
        .byte(0xc7d)
        .context("player first-person byte is unknown")?
        != 0;
    Ok(produce_eye(&EyeInputs {
        owner: Some(pose),
        first_person,
        bone,
        owner_world_bits: Some(owner_world.map(f32::to_bits)),
        euler_order4: &euler_order4_matrix,
        bob: view_bob(reset)?,
    })?)
}

/// 0x801048d0 over the player: the producer runs only while +0x5b0 is clear.
/// `recompute` is the player update's direct producer call (0x800f9610), which
/// refreshes the caches even when they are already computed.
pub(in crate::game::player) fn read_eye(
    player: &mut Owned,
    world: &World,
    recompute: bool,
) -> Result<(CacheRead, Option<u16>)> {
    let item = player.base.item().context("camera player item is absent")?;
    let mut slot = cached_view(player)?;
    slot.computed &= !recompute;
    let mut bone_index = None;
    let read = if slot.computed {
        read_view_cache(&mut slot, || Err(EyeUnresolved::Pending("computed cache")))?
    } else {
        let (bone, index) = camera_bone(player, world, item)?;
        bone_index = index;
        let owner = world.item(item)?;
        let production = produce(owner, &player.reset, bone)?;
        read_view_cache(&mut slot, || Ok(production))?
    };
    if let Some(EyeProduction::Written(writes)) = read.produced {
        let view = writes.view;
        player
            .base
            .store_view_cache([view.eye, view.target, view.up].map(|v| v.map(f32::to_bits)))?;
    } else {
        ensure!(
            read.produced.is_none(),
            "eye producer returned without caches the camera could copy"
        );
    }
    Ok((read, bone_index))
}

/// The handler update and its commit.
pub(crate) fn update(
    player: &mut Owned,
    camera: &mut Camera,
    view: &mut RenderView,
    world: &mut World,
    rng: &mut SourceRngOwner,
    session_mode: u32,
) -> Result<Update> {
    ensure!(
        view.camera_linked && player.base.render_view_linked(),
        "camera update requires the linked render view"
    );
    // 0x80261670: the post-blend hook runs only in session modes 1 and 2.
    ensure!(
        !matches!(session_mode, 1 | 2),
        "network camera post-blend hook is not reconstructed"
    );
    ensure!(
        player.base.byte(0x724) == Some(0),
        "player view override is not reconstructed"
    );
    // With the transition byte +0x908 clear, no PlayerNew field changes the
    // result, and a zero amplitude leaves the frame counter unobservable.
    ensure!(
        !camera.init.handler.transition.active && camera.init.handler.shake_amplitude == 0.0,
        "camera transition or shake needs its producer"
    );
    let (read, camera_bone) = read_eye(player, world, false)?;
    let source = PlayerCameraSource {
        view: read.cache,
        fov_degrees: word(player.base.word(0x720), "player field of view is unknown")?,
        view_override: ViewOverride::Inactive,
        player_new: None,
        render_camera_present: true,
        post_blend_hook: PostBlendHook::NotRequested,
    };
    let frame = update_camera_frame(
        &camera.init.handler,
        CameraFrameInputs {
            source: Some(&source),
            frame_counter: 0,
            previous_view_eye: [view.eye[0], view.eye[1], view.eye[2]],
            // The ten shake slots are zero from boot and nothing added one.
            proximity_intensities: [None; PROXIMITY_SOURCE_COUNT],
            rng,
            rng_budget: source_rng::Budget { draws: 1_000_000 },
            previous_fov_degrees: Some(view.fov_degrees),
        },
    )?;
    camera.init.handler = frame.handler;
    let lanes = |v: [f32; 3]| [v[0], v[1], v[2], 0.0];
    view.eye = lanes(frame.view.eye);
    view.target = lanes(frame.view.target);
    view.up = lanes(frame.view.up);
    view.fov_degrees = frame.view.fov_degrees;
    // The source evaluation moves the camera item to the eye and turns it.
    let evaluation = frame.source.context("camera update lost its source")?;
    let item = world.item_mut(camera.item)?;
    item.set_pose(
        view.eye.map(f32::to_bits),
        [
            evaluation.actor_pitch,
            evaluation.actor_yaw,
            evaluation.roll,
            0.0,
        ]
        .map(f32::to_bits),
    );
    camera.mark_updated()?;
    Ok(Update {
        frame,
        produced: read.produced.is_some(),
        camera_bone,
    })
}
