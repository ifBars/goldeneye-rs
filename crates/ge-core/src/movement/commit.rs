//! Player locomotion commit: PlayerNew virtual +0x1c8 (8012a1d0), root-motion
//! conversion 80101dc0 and the commit 80101ec0. On-foot translation comes from
//! the animator's root motion; no walk/run speed constants are applied here.
use super::body::{ItemPose, PathBody};
use super::math::{self, Vec4, ZERO};
use crate::animation::root_motion::{self, RootSample};
use crate::collision::frame::CollisionFrame;
use anyhow::Result;

/// Player fields read or written by the commit path.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerMotion {
    /// +0x578 seconds supplied to the player seconds stage.
    pub dt: f32,
    /// +0x968: local-frame linear velocity (root motion or mode output).
    pub local_velocity: Vec4,
    /// +0x978: Euler angular velocity.
    pub angular_velocity: Vec4,
    /// +0x590: extra world displacement for this commit.
    pub world_displacement: Vec4,
    /// +0x5a0: extra Euler displacement for this commit.
    pub angular_displacement: Vec4,
    /// +0x57c: root motion enabled.
    pub root_motion_enabled: bool,
    /// +0x580 when +0x57d is set; otherwise the item rotation is the frame.
    pub facing_override: Option<Vec4>,
    /// +0x70c: current animation mode hash, selects the root-motion channel.
    pub mode_hash: u32,
    /// +0xe68: copy of the committed local velocity.
    pub local_velocity_copy: Vec4,
    /// +0xc30: accumulated physics displacement.
    pub accumulated_displacement: Vec4,
}

/// Outputs of animator sampler 80307aa0 and quaternion conversion 8036da60
/// (Euler order four). Build it with [`RootMotionSample::from_root`] from
/// [`crate::animation::root_motion::sample_root_motion`]; the script node's
/// root virtual behind that sampler stays caller-supplied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RootMotionSample {
    pub translation: Vec4,
    pub euler: Vec4,
}

impl RootMotionSample {
    /// Source 80101dc0 between the sampler call and the dt division: the
    /// translation is copied and the rotation delta becomes Euler order four.
    pub fn from_root(sample: &RootSample) -> Self {
        let (translation, euler) = root_motion::locomotion_delta(sample);
        Self { translation, euler }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CommitOutcome {
    /// Added by the source to global 806eba78; its consumer is unknown.
    pub horizontal_distance: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StageOutcome {
    /// 80108d70 reported nonzero; nothing ran.
    Gated,
    Ran {
        root_motion_applied: bool,
        /// None when the item has no physics owner.
        commit: Option<CommitOutcome>,
    },
}

/// Channel argument passed to 80307aa0 for the current mode hash.
pub fn root_motion_channel(mode_hash: u32) -> u32 {
    let relative = mode_hash.wrapping_sub(0x0900_0000);
    let in_range = |base: u32, span: u32| relative.wrapping_sub(base) <= span;
    if in_range(0x40e, 3) || in_range(0x295, 1) || in_range(0x28e, 1) {
        4
    } else {
        3
    }
}

/// Source 80101dc0 after sampling: deltas become per-second velocities.
pub fn apply_root_motion(motion: &mut PlayerMotion, sample: RootMotionSample) {
    let inverse = math::reciprocal_or_zero(motion.dt);
    motion.local_velocity = math::scale(sample.translation, inverse);
    motion.angular_velocity = math::scale(sample.euler, inverse);
}

/// Source 80101ec0. `euler_order4` stands for 802a54d0 with order code four;
/// pass [`crate::animation::rotation::euler_order4_matrix`] (Ry·Rx·Rz,
/// column-major). Nothing is written when it fails.
pub fn commit(
    motion: &mut PlayerMotion,
    item: &mut ItemPose,
    body: Option<&mut PathBody>,
    euler_order4: &dyn Fn(Vec4) -> Result<[f32; 16]>,
) -> Result<Option<CommitOutcome>> {
    let Some(body) = body else {
        return Ok(None);
    };
    let mut next = motion.clone();
    let mut pose = item.clone();
    let frame = euler_order4(motion.facing_override.unwrap_or(pose.rotation))?;
    let linear = math::scale(next.local_velocity, next.dt);
    let angular = math::scale(next.angular_velocity, next.dt);
    let world = math::transform(&frame, linear);
    let mut total = [
        world[0] + next.world_displacement[0],
        world[1] + next.world_displacement[1],
        world[2] + next.world_displacement[2],
        0.,
    ];
    let displacement = total;
    let angular_total = math::add(angular, next.angular_displacement);
    let rotated = math::add(pose.rotation, angular_total);
    pose.rotation = [
        math::wrap_angle(rotated[0]),
        math::wrap_angle(rotated[1]),
        math::wrap_angle(rotated[2]),
        rotated[3],
    ];
    let inverse_dt = math::reciprocal_or_zero(next.dt);
    let world_velocity = math::scale(total, inverse_dt);
    next.angular_velocity = math::scale(angular_total, inverse_dt);
    let facing = euler_order4(pose.rotation)?;
    let local_from_world = CollisionFrame::from_record(&facing, 0)?.local_from_world;
    next.local_velocity = math::transform(&local_from_world, world_velocity);
    next.world_displacement = ZERO;
    next.angular_displacement = ZERO;
    total[1] = 0.;
    let squared = total[2].mul_add(total[2], total[0] * total[0] + total[1] * total[1]);
    let horizontal_distance = if squared == 0. {
        0.
    } else {
        math::newton_length(squared)
    };

    body.displacement = displacement;
    *motion = next;
    *item = pose;
    Ok(Some(CommitOutcome {
        horizontal_distance,
    }))
}

/// Source 8012a1d0. `gate_blocked` is the 80108d70 result. When root motion is
/// enabled, `sample` is None only for an absent animator component (type
/// 0x1020017); a sampler failure must be reported before calling.
pub fn locomotion_stage(
    motion: &mut PlayerMotion,
    item: &mut ItemPose,
    mut body: Option<&mut PathBody>,
    gate_blocked: bool,
    sample: Option<RootMotionSample>,
    euler_order4: &dyn Fn(Vec4) -> Result<[f32; 16]>,
) -> Result<StageOutcome> {
    if gate_blocked {
        return Ok(StageOutcome::Gated);
    }
    let mut next = motion.clone();
    let mut root_motion_applied = false;
    if next.root_motion_enabled
        && let Some(sample) = sample
    {
        apply_root_motion(&mut next, sample);
        root_motion_applied = true;
    }
    let commit = commit(&mut next, item, body.as_deref_mut(), euler_order4)?;
    next.local_velocity_copy = next.local_velocity;
    if let Some(body) = body {
        next.accumulated_displacement = math::add(next.accumulated_displacement, body.displacement);
    }
    *motion = next;
    Ok(StageOutcome::Ran {
        root_motion_applied,
        commit,
    })
}
