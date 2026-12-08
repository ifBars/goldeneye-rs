//! Camera item source evaluation (0x80261120): copy the player's view caches,
//! derive roll against the level up vector, apply the handler transition blend
//! and write the render actor's yaw/pitch and the render camera FOV.
use super::CameraUnresolved;
use super::trig::{HALF_PI, acos_wide, atan2_wide, wrap_angle};
use super::vector::{
    Vec3, add, cross, dot, length_squared, normalize_axis, normalize_direction, scale, sub,
};

/// Player view caches copied by 0x801048d0: eye (+0x5b4), target (+0x5c4)
/// and up (+0x5d4). Their producer (player virtual +0x178, 0x80137cf0) needs
/// the evaluated camera bone and owner transform and is not reconstructed here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerViewCache {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
}

/// Player byte +0x724 and its raw eye/orientation words (+0x728, +0x738).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewOverride {
    Inactive,
    Active {
        eye: [f32; 4],
        orientation: [f32; 4],
    },
}

/// The 0x8025e290 hook runs when the global camera mode word is 1 or 2 and
/// PlayerNew byte +0x702 is nonzero. The caller decides that from its own
/// evidence; it is not inferred here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostBlendHook {
    NotRequested,
    Requested,
}

/// Fields read only when the user's player passes the PlayerNew class check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerNewView {
    /// Byte +0xc7d (set to 1 by the PlayerNew reset).
    pub flag_c7d: bool,
    /// Byte +0xeec.
    pub flag_eec: bool,
    /// Base +0x67c: remaining transition time.
    pub transition_remaining: f32,
    /// Base +0x680: transition duration.
    pub transition_duration: f32,
    /// Base +0x578 (getter 0x80261660): per-update decrement.
    pub transition_step: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerCameraSource {
    pub view: PlayerViewCache,
    /// Base +0x720, in degrees (the player constructor input is 49.0).
    pub fov_degrees: f32,
    pub view_override: ViewOverride,
    pub player_new: Option<PlayerNewView>,
    /// Base +0x570 is non-null.
    pub render_camera_present: bool,
    pub post_blend_hook: PostBlendHook,
}

/// Handler transition fields: active byte +0x908, FOV +0x924, eye +0x928,
/// target +0x938.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandlerTransition {
    pub active: bool,
    pub fov_degrees: f32,
    pub eye: Vec3,
    pub target: Vec3,
}

/// The scheduled camera handler fields this rule set reads and writes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraHandler {
    /// Word +0x8f0; mode 10 skips the source update.
    pub mode: u32,
    /// +0x730.
    pub eye: Vec3,
    /// +0x720.
    pub target: Vec3,
    /// +0xaa4.
    pub roll: f32,
    /// +0xaa8, added to roll only when the view up vector is built.
    pub extra_roll: f32,
    /// +0x4cc, consumed and cleared by the periodic shake every update.
    pub shake_amplitude: f32,
    /// Byte +0xad0; nonzero keeps the view up vector at +Y.
    pub fixed_up: bool,
    pub transition: HandlerTransition,
}

/// Writes performed by one source evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceEvaluation {
    pub eye: Vec3,
    pub target: Vec3,
    pub roll: f32,
    /// Render actor +0xdc.
    pub actor_yaw: f32,
    /// Render actor +0xd8.
    pub actor_pitch: f32,
    /// Render camera +0x32c; `None` when the source has no render camera.
    pub render_camera_fov_degrees: Option<f32>,
    /// Written-back base +0x67c when the transition blend ran.
    pub transition_remaining: Option<f32>,
}

/// Level up vector (0x802607f0): reject `hint` against the unit direction,
/// then try +Y and +Z. When every candidate is shorter than 1e-6 the source
/// logs and leaves the hint unchanged.
pub(crate) fn level_up(direction: Vec3, hint: Vec3) -> Vec3 {
    let threshold = f32::from_bits(0x3586_37bd);
    let candidates = [
        sub(hint, scale(direction, dot(hint, direction))),
        sub([0.0, 1.0, 0.0], scale(direction, direction[1])),
        sub([0.0, 0.0, 1.0], scale(direction, direction[2])),
    ];
    for candidate in candidates {
        let len = length_squared(candidate).sqrt();
        if len >= threshold {
            return scale(candidate, 1.0 / len);
        }
    }
    hint
}

/// Signed roll between the player's up cache and the level up vector.
pub(crate) fn roll_from_up(direction: Vec3, player_up: Vec3) -> f32 {
    let level = level_up(direction, [0.0, 1.0, 0.0]);
    let cosine = dot(player_up, level);
    let clamped = cosine.clamp(-1.0, 1.0);
    let roll = acos_wide(clamped);
    let axis = normalize_axis(cross(player_up, level));
    if dot(axis, direction) < 0.0 {
        -roll
    } else {
        roll
    }
}

/// Render actor yaw and pitch from the view direction.
pub(crate) fn yaw_pitch(eye: Vec3, target: Vec3) -> (f32, f32) {
    let d = sub(target, eye);
    let yaw = atan2_wide(d[0], d[2]);
    let horizontal = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let floor = f32::from_bits(0x3c23_d70a);
    let horizontal = if horizontal >= floor {
        horizontal
    } else {
        floor
    };
    let pitch = wrap_angle(atan2_wide(horizontal, d[1]) - HALF_PI);
    (yaw, pitch)
}

/// Evaluate the camera source for one handler update.
pub fn evaluate_source(
    handler: &CameraHandler,
    source: &PlayerCameraSource,
) -> Result<SourceEvaluation, CameraUnresolved> {
    let mut eye = source.view.eye;
    let mut target = source.view.target;
    let direction = normalize_direction(sub(target, eye));
    let roll = roll_from_up(direction, source.view.up);
    if let ViewOverride::Active { .. } = source.view_override {
        return Err(CameraUnresolved::ViewOverride);
    }

    let mut fov = source.fov_degrees;
    let mut transition_remaining = None;
    let transition = handler.transition;
    if let Some(player) = source.player_new {
        if !player.flag_c7d && player.flag_eec && transition.active {
            fov = transition.fov_degrees;
        }
        if player.transition_remaining != 0.0 && transition.active {
            let mut remaining = player.transition_remaining - player.transition_step;
            if remaining < 0.0 {
                remaining = 0.0;
            }
            transition_remaining = Some(remaining);
            let t = remaining / player.transition_duration;
            let u = 1.0 - t;
            eye = add(scale(eye, u), scale(transition.eye, t));
            target = add(scale(target, u), scale(transition.target, t));
            fov = fov * u + transition.fov_degrees * t;
        }
    }
    if source.post_blend_hook == PostBlendHook::Requested {
        return Err(CameraUnresolved::PostBlendHook);
    }

    let (actor_yaw, actor_pitch) = yaw_pitch(eye, target);
    let finite =
        eye.iter().chain(&target).all(|v| v.is_finite()) && fov.is_finite() && roll.is_finite();
    if !finite {
        return Err(CameraUnresolved::NonFinite("camera source evaluation"));
    }
    Ok(SourceEvaluation {
        eye,
        target,
        roll,
        actor_yaw,
        actor_pitch,
        render_camera_fov_degrees: source.render_camera_present.then_some(fov),
        transition_remaining,
    })
}
