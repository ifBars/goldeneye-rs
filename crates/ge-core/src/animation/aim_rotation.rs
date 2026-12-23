//! The aim rotation `800f86b0` applies to one first-person bone after the
//! pose evaluation and before the eye producer: a turn about a model-space
//! axis, expressed in the bone's own frame and appended to its local
//! rotation. Host `sin_cos` rules apply.
use super::rotation::sin_cos;
use anyhow::{Result, ensure};

/// Skin tag of the rotated first-person bone (`80100020`).
pub const FIRST_PERSON_AIM_TAG: u32 = 0x0e00_0002;

/// `800fa3c0` -> `8036d520` -> `8004b440`: `local * quat(axis in bone frame,
/// angle)`. `model` is the bone's model-space matrix in source memory order.
pub fn rotate_about_model_axis(
    local_bits: [u32; 4],
    model_bits: &[u32; 16],
    axis: [f32; 3],
    angle: f32,
) -> Result<[u32; 4]> {
    let m = model_bits.map(f32::from_bits);
    let bone_axis: [f32; 3] = std::array::from_fn(|row| {
        axis[2] * m[row * 4 + 2] + axis[0] * m[row * 4] + axis[1] * m[row * 4 + 1]
    });
    let (sine, cosine) = sin_cos(angle * 0.5)?;
    let b = [
        bone_axis[0] * sine,
        bone_axis[1] * sine,
        bone_axis[2] * sine,
        cosine,
    ];
    let a = local_bits.map(f32::from_bits);
    let out = [
        (a[1] * b[2] + a[3] * b[0] + a[0] * b[3]) - a[2] * b[1],
        (a[2] * b[0] + a[3] * b[1] + a[1] * b[3]) - a[0] * b[2],
        (a[0] * b[1] + a[3] * b[2] + a[2] * b[3]) - a[1] * b[0],
        ((a[3] * b[3] - a[0] * b[0]) - a[1] * b[1]) - a[2] * b[2],
    ];
    ensure!(
        out.iter().all(|v| v.is_finite()),
        "unsupported nonfinite aim rotation"
    );
    Ok(out.map(f32::to_bits))
}

#[cfg(test)]
#[path = "tests/aim_rotation.rs"]
mod tests;
