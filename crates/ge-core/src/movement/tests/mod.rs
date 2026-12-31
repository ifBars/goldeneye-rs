//! Synthetic fixtures only: hand-chosen numbers and analytic frames, no
//! extracted game data.
mod barrier;
mod body;
mod commit;
mod contact;
mod crouch;
mod fall;
mod locomotion;
mod vault;

use super::body::{ItemPose, PathBody};
use super::math::ZERO;

pub(super) fn body() -> PathBody {
    PathBody {
        flags: 0,
        contact: 0,
        snapshot_position: ZERO,
        snapshot_rotation: ZERO,
        snapshot_displacement: ZERO,
        snapshot_rotation_delta: ZERO,
        field_9c: ZERO,
        applied_displacement: ZERO,
        displacement: ZERO,
        rotation_delta: ZERO,
        pending_displacement: ZERO,
        push_out: ZERO,
        field_fc: ZERO,
        correction: ZERO,
        rotation_correction: ZERO,
        field_12c: ZERO,
        field_13c: ZERO,
        vertical_speed: 0.,
        gravity: 30.,
        rest_reference_y: 0.,
        rest_frames: 0,
        contact_depth: 0.,
        countdown: 0,
        previous_contact: 0,
        moved: 0,
        ground_latch: 0,
        touch_latch: 0,
        byte_1fd: 0,
        tracks_contact_depth: 0,
    }
}

pub(super) fn item() -> ItemPose {
    ItemPose {
        position: [1., 2., 3., 0.],
        rotation: ZERO,
        flags: 0,
    }
}

pub(super) fn identity() -> [f32; 16] {
    let mut m = [0.; 16];
    for i in 0..4 {
        m[i * 4 + i] = 1.;
    }
    m
}

/// Synthetic quarter turn mapping local +X to world +Z (column-major). Not the
/// unresolved order-four builder; only a fixed test frame.
pub(super) fn quarter_turn() -> [f32; 16] {
    [
        0., 0., 1., 0., //
        0., 1., 0., 0., //
        -1., 0., 0., 0., //
        0., 0., 0., 1.,
    ]
}
