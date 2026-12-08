//! Handler shake rules: the periodic one-shot shake (0x80260b90) and the
//! proximity jitter (0x8025eba0). Neither producer of their inputs (the
//! amplitude writer, the global frame counter, the ten shake-source
//! intensities) is reconstructed here.
use super::handler::CameraHandler;
use super::trig::{fast_sin, fast_sincos};
use super::vector::{Vec3, add, length_squared, sub};
use crate::mission::source_rng::{Budget, SourceRngOwner};
use anyhow::Result;
use std::cmp::Ordering;

/// The proximity jitter scans this many 0x44-byte shake-source slots.
pub const PROXIMITY_SOURCE_COUNT: usize = 10;

/// Euler rotation (x, y, z) composed as the inline paired-single matrix and
/// applied to a row vector.
fn rotate_euler(euler: Vec3, v: Vec3) -> Vec3 {
    let (sx, cx) = fast_sincos(euler[0]);
    let (sy, cy) = fast_sincos(euler[1]);
    let (sz, cz) = fast_sincos(euler[2]);
    let row0 = [
        cy * cz,
        (sx * sy).mul_add(cz, cx * sz),
        (-cx * sy).mul_add(cz, sx * sz),
    ];
    let row1 = [
        -(cy * sz),
        -((sx * sy).mul_add(sz, -(cx * cz))),
        -((-cx * sy).mul_add(sz, -(sx * cz))),
    ];
    let row2 = [sy, -sx * cy, cx * cy];
    std::array::from_fn(|i| row2[i].mul_add(v[2], row1[i].mul_add(v[1], row0[i] * v[0])))
}

/// Periodic shake: roll, target height and a yaw wobble around the eye, all
/// scaled by the one-shot amplitude, which is then cleared.
pub fn apply_periodic_shake(handler: &mut CameraHandler, frame_counter: u32) {
    let counter = frame_counter as f32;
    let rate = f32::from_bits(0x3d4c_cccd);
    let amplitude = handler.shake_amplitude;
    let wave = fast_sin(rate * counter);
    handler.roll += amplitude * (rate * wave);
    let mut target = handler.target;
    let lift = f32::from_bits(0x3c4c_cccd) * fast_sin(0.5 * counter);
    target[1] += amplitude * lift;
    let offset = sub(target, handler.eye);
    let yaw = f32::from_bits(0x3dcc_cccd) * fast_sin(rate * counter);
    let euler = [0.0 * amplitude, yaw * amplitude, 0.0 * amplitude];
    handler.target = add(rotate_euler(euler, offset), handler.eye);
    handler.shake_amplitude = 0.0;
}

/// Result of a proximity jitter scan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProximityJitter {
    /// Slot whose byte +0x2d is set; `None` when the maximum stayed below 0.001.
    pub selected_slot: Option<usize>,
    pub target: Vec3,
}

fn below_or_equal(a: f32, b: f32) -> bool {
    matches!(a.partial_cmp(&b), Some(Ordering::Less | Ordering::Equal))
}

fn unit_draw(rng: &mut SourceRngOwner, budget: Budget) -> Result<f32> {
    let value = rng.draw_u32(budget)? >> 1;
    Ok(value as f32 * f32::from_bits(0x3000_0000))
}

/// Proximity jitter. `intensities[i]` is `None` for an inactive slot and the
/// slot's 0x800e4b50 result otherwise. Three draws from the shared source RNG
/// perturb the target by up to `max * |target - previous_view_eye| * tan(5deg)`.
pub fn apply_proximity_jitter(
    target: Vec3,
    previous_view_eye: Vec3,
    intensities: &[Option<f32>; PROXIMITY_SOURCE_COUNT],
    rng: &mut SourceRngOwner,
    budget: Budget,
) -> Result<ProximityJitter> {
    let mut best = -1.0f32;
    let mut slot = None;
    let active = intensities
        .iter()
        .enumerate()
        .filter_map(|(index, value)| value.map(|value| (index, value)));
    for (index, value) in active {
        // A NaN intensity compares unordered and replaces the running maximum.
        if !below_or_equal(value, best) {
            best = value;
            slot = Some(index);
        }
    }
    if best < f32::from_bits(0x3a83_126f) {
        return Ok(ProximityJitter {
            selected_slot: None,
            target,
        });
    }
    let distance_sq = length_squared(sub(target, previous_view_eye));
    let distance = if distance_sq == 0.0 {
        0.0
    } else {
        distance_sq.sqrt()
    };
    let tangent = f64::from_bits(0x3fb6_5718_4000_0000).tan() as f32;
    let magnitude = best * (distance * tangent);
    let mut jittered = target;
    for component in &mut jittered {
        let draw = unit_draw(rng, budget)?;
        let low = -magnitude;
        *component += low + (magnitude - low) * draw;
    }
    Ok(ProximityJitter {
        selected_slot: slot,
        target: jittered,
    })
}
