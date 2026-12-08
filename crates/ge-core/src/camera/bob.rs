//! First-person view adjustment (0x80138be0), applied by the player eye
//! producer to its eye/target caches before the camera handler copies them.
//! The phase, amplitude and dip writers are not reconstructed here.
use super::handler::PlayerViewCache;
use super::trig::{FOUR_PI, HALF_PI, TWO_PI, fast_sin};
use super::vector::{Vec3, add, scale};

/// Inputs read by the view adjustment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewBob {
    /// Global byte 0x806e949d (initialized data 1; no direct writer found).
    pub enabled: bool,
    /// Player +0x99c.
    pub scale: f32,
    /// Player +0xeb0 (horizontal).
    pub horizontal: f32,
    /// Player +0xeb4 (vertical).
    pub vertical: f32,
    /// Player +0xeb8.
    pub gain: f32,
    /// Player +0xebc.
    pub phase: f32,
    /// Player +0xec0.
    pub gain_scale: f32,
    /// Player byte +0xec8.
    pub dip_active: bool,
    /// Player +0xecc.
    pub dip_phase: f32,
    /// Global 0x806e94a4 (initialized data 0.1).
    pub dip_scale: f32,
}

impl ViewBob {
    /// Initialized-data globals with the given per-player fields zeroed.
    pub fn initial_globals() -> Self {
        Self {
            enabled: true,
            scale: 0.0,
            horizontal: 0.0,
            vertical: 0.0,
            gain: 0.0,
            phase: 0.0,
            gain_scale: 0.0,
            dip_active: false,
            dip_phase: 0.0,
            dip_scale: f32::from_bits(0x3dcc_cccd),
        }
    }
}

/// Offset eye and target along the source basis rows `right` (matrix bytes
/// 0x00..0x0c) and `up` (0x10..0x1c).
pub fn apply_view_bob(
    view: PlayerViewCache,
    right: Vec3,
    up: Vec3,
    bob: &ViewBob,
) -> PlayerViewCache {
    let mut eye = view.eye;
    let mut target = view.target;
    if bob.enabled {
        let horizontal = bob.scale * bob.horizontal;
        let vertical = bob.scale * bob.vertical;
        let sway = horizontal * fast_sin(HALF_PI + TWO_PI * bob.phase);
        let lift = vertical * fast_sin(FOUR_PI * bob.phase);
        let gain = bob.gain_scale * bob.gain;
        let side = scale(right, sway * gain);
        let rise = scale(up, lift * gain);
        eye = add(add(eye, side), rise);
        target = add(add(target, side), rise);
    }
    if bob.dip_active {
        let dip = bob.dip_scale * fast_sin(HALF_PI * bob.dip_phase);
        let offset = scale(up, dip);
        eye = add(eye, offset);
        target = add(target, offset);
    }
    PlayerViewCache {
        eye,
        target,
        up: view.up,
    }
}
