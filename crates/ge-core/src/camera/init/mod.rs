//! Camera item handler initialization (virtual +0x10, 0x8025ccf0) and the
//! mode setter 0x8025db50, as reached by phase-21 camera creation
//! (0x801c8240 -> item factory 0x8027fe80 -> init, then mode 0).
//!
//! Only the fields the camera rule set reads are produced. The handler
//! transition values (+0x924/+0x928/+0x938) are not written by init; they stay
//! unobservable while the transition byte +0x908 is clear (init clears it).
use super::handler::{CameraHandler, HandlerTransition};
use super::trig::{PI, fast_cos, fast_sin};
use super::vector::Vec3;

/// Initialized small-data globals read by init. `initial()` uses their
/// initialized values; a caller with later writes must supply them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandlerInitGlobals {
    /// sda 0x806e9be4 -> +0xa84 (eye/target height above the player item).
    pub height: f32,
    /// sda 0x806e9bec -> +0xa74 (orbit pitch).
    pub pitch: f32,
}

impl HandlerInitGlobals {
    pub fn initial() -> Self {
        Self {
            height: f32::from_bits(0x3fcc_cccd),
            pitch: f32::from_bits(0x3fc0_0000),
        }
    }
}

/// The player item found through the user whose creation byte +0x10c is set
/// (+0x7b8): position +0xf8 and rotation +0xd8, raw lanes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetItem {
    pub position: [f32; 4],
    pub rotation: [f32; 4],
}

/// Third-person orbit fields used by the mode-0 eye seed (0x8025f730).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitSeed {
    /// +0xa84.
    pub height: f32,
    /// +0xa74.
    pub pitch: f32,
    /// +0xa78: pi + item yaw, or zero without an item.
    pub yaw: f32,
    /// +0xa7c (1.5).
    pub radius: f32,
    /// +0xa8c (-FLT_MAX): eye height floor.
    pub floor: f32,
    /// Byte +0xae8 (cleared by init) selects the +0xab4 pitch offset.
    pub pitch_offset: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HandlerInit {
    pub handler: CameraHandler,
    pub orbit: OrbitSeed,
    /// Camera item position (+0xf8) written from the eye seed; +0x8e cleared.
    pub item_position: [f32; 4],
    /// +0x740: player item position raised by the height, or zero.
    pub follow_point: [f32; 4],
    /// The transition values were not written; only the cleared byte is.
    pub transition_values_written: bool,
}

/// Target seed 0x8025f6e0: the player item position raised by +0xa84.
pub fn seed_target(item: Option<&TargetItem>, height: f32) -> [f32; 4] {
    match item {
        None => [0.0; 4],
        Some(item) => [
            item.position[0],
            height + item.position[1],
            item.position[2],
            0.0,
        ],
    }
}

/// Mode-0 eye seed 0x8025f730: orbit around the target seed.
pub fn seed_eye_mode0(item: Option<&TargetItem>, orbit: &OrbitSeed) -> [f32; 4] {
    let mut eye = seed_target(item, orbit.height);
    let pitch = orbit.pitch + orbit.pitch_offset.unwrap_or(0.0);
    let reach = orbit.radius - f32::from_bits(0x3d4c_cccd);
    let lean = fast_sin(pitch);
    eye[0] += lean * (reach * fast_sin(orbit.yaw));
    eye[2] += lean * (reach * fast_cos(orbit.yaw));
    eye[1] += reach * fast_cos(pitch);
    // `cror gt|eq`: an ordered floor at or above the height replaces it.
    if matches!(
        orbit.floor.partial_cmp(&eye[1]),
        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
    ) {
        eye[1] = orbit.floor;
    }
    eye[3] = 0.0;
    eye
}

fn xyz(v: [f32; 4]) -> Vec3 {
    [v[0], v[1], v[2]]
}

/// 0x8025ccf0 for the fields this rule set owns.
pub fn initialize_handler(item: Option<&TargetItem>, globals: HandlerInitGlobals) -> HandlerInit {
    let orbit = OrbitSeed {
        height: globals.height,
        pitch: globals.pitch,
        yaw: item.map_or(0.0, |item| PI + item.rotation[1]),
        radius: f32::from_bits(0x3fc0_0000),
        floor: f32::from_bits(0xff7f_ffff),
        pitch_offset: None,
    };
    let follow_point = match item {
        None => [0.0; 4],
        Some(item) => [
            item.position[0],
            item.position[1] + globals.height,
            item.position[2],
            item.position[3],
        ],
    };
    // Mode is written zero before the eye seed reads it.
    let eye = seed_eye_mode0(item, &orbit);
    let target = seed_target(item, globals.height);
    let handler = CameraHandler {
        mode: 0,
        eye: xyz(eye),
        target: xyz(target),
        roll: 0.0,
        extra_roll: 0.0,
        shake_amplitude: 0.0,
        fixed_up: false,
        transition: HandlerTransition {
            active: false,
            fov_degrees: 0.0,
            eye: [0.0; 3],
            target: [0.0; 3],
        },
    };
    HandlerInit {
        handler,
        orbit,
        item_position: eye,
        follow_point,
        transition_values_written: false,
    }
}

/// Camera item physics flag write by the mode setter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicsFlags {
    /// No physics component (+0x158 NULL).
    Absent,
    /// Mode 10: flags |= 0x302.
    Set302,
    /// Other modes: flags &= 0xfcfd.
    Clear302,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeChange {
    /// Old mode 0 and new mode 7 return after clearing +0xad7/+0x7dd; the
    /// mode word is unchanged.
    KeptZeroForSeven,
    Applied {
        /// Old mode 0x16 calls 0x8001e140 first (not reconstructed).
        leave_mode_22_hook: bool,
        /// New mode 10 from another mode calls 0x802600e0 (not reconstructed).
        enter_mode_10_hook: bool,
        physics: PhysicsFlags,
    },
}

/// 0x8025db50 for the mode word and the branches that decide side effects.
pub fn set_mode(handler: &mut CameraHandler, mode: u32, physics_present: bool) -> ModeChange {
    let old = handler.mode;
    if old == 0 && mode == 7 {
        return ModeChange::KeptZeroForSeven;
    }
    let physics = match (physics_present, mode == 10) {
        (false, _) => PhysicsFlags::Absent,
        (true, true) => PhysicsFlags::Set302,
        (true, false) => PhysicsFlags::Clear302,
    };
    handler.mode = mode;
    ModeChange::Applied {
        leave_mode_22_hook: old == 0x16,
        enter_mode_10_hook: mode == 10 && old != 10,
        physics,
    }
}

#[cfg(test)]
mod tests;
