//! Gameplay camera handler rules reconstructed from static SJBE52 revision-zero
//! evidence: the scheduled camera item update, its periodic and proximity
//! shake, the first-person view adjustment and the view/projection hand-off.
//!
//! These are pure frame rules over explicit inputs. Nothing here is wired into
//! the live mission, and no player, pose or camera readiness is implied. Inputs
//! whose original producers are not reconstructed (aim input, bone pose, shake
//! sources, frame counter) must be supplied by a caller that owns that
//! evidence; unresolved branches return [`CameraUnresolved`] instead of a
//! substitute result.
mod bob;
mod bob_state;
pub mod display;
mod eye;
mod frame;
mod handler;
mod init;
mod owner;
mod shake;
mod sources;
mod trig;
mod vector;
mod view;

pub use bob::{ViewBob, apply_view_bob};
pub use bob_state::{
    BobGlobals, BobPosture, BobPresets, BobState, initial_bob_state, update_bob_state, view_bob,
};
pub use eye::{
    CacheRead, CameraBone, EyeInputs, EyeProduction, EyeUnresolved, EyeWrites, OwnerItemPose,
    SourceReturn, ViewCacheSlot, produce_eye, read_view_cache,
};
pub use frame::{CameraFrame, CameraFrameInputs, update_camera_frame};
pub use handler::{
    CameraHandler, HandlerTransition, PlayerCameraSource, PlayerNewView, PlayerViewCache,
    PostBlendHook, SourceEvaluation, ViewOverride, evaluate_source,
};
pub use init::{
    HandlerInit, HandlerInitGlobals, ModeChange, OrbitSeed, PhysicsFlags, TargetItem,
    initialize_handler, seed_eye_mode0, seed_target, set_mode,
};
pub use owner::{ItemTransform, root_item_matrix};
pub use shake::{
    PROXIMITY_SOURCE_COUNT, ProximityJitter, apply_periodic_shake, apply_proximity_jitter,
};
pub use sources::{
    ShakeRequest, ShakeSlot, ShakeSourceTable, ShakeSourceUnresolved, ShakeTick, SourceOwner,
};
pub use trig::{fast_cos, fast_sin, fast_sincos, wrap_angle};
pub use vector::Vec3;
pub use view::{
    CameraView, ProjectionInputs, ViewConfig, build_view_up, column_major_view_projection,
    configure_view, sdk_cotangent, sdk_fov_degrees,
};

use std::fmt;

/// A branch whose original behavior or inputs are not yet reconstructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraUnresolved {
    /// Handler mode 10 skips the source update; its remaining path is unmapped.
    HandlerMode10,
    /// Player byte +0x724 selects an eye/orientation override whose
    /// orientation conversion (0x8013f750/0x80048f00) is not reconstructed.
    ViewOverride,
    /// The post-blend hook 0x8025e290 was requested by the global mode and
    /// PlayerNew byte +0x702; its body is not reconstructed.
    PostBlendHook,
    /// The source has no render camera, so no projection FOV was written.
    MissingRenderCamera,
    /// A required result was not finite (for example a zero transition
    /// duration). The original would continue with the value; this rule set
    /// refuses to publish it.
    NonFinite(&'static str),
    /// An owner item transform branch that is not reconstructed.
    ItemTransform(&'static str),
}

impl fmt::Display for CameraUnresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HandlerMode10 => f.write_str("camera handler mode 10 is not reconstructed"),
            Self::ViewOverride => f.write_str("player view override conversion is unresolved"),
            Self::PostBlendHook => f.write_str("camera post-blend hook is unresolved"),
            Self::MissingRenderCamera => f.write_str("camera source has no render camera"),
            Self::NonFinite(what) => write!(f, "non-finite camera value: {what}"),
            Self::ItemTransform(what) => write!(f, "unresolved camera owner: {what}"),
        }
    }
}

impl std::error::Error for CameraUnresolved {}

#[cfg(test)]
mod tests;
