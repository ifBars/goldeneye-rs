//! Mutable placement pose cache and context propagation for actor components.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
mod rotation;
mod trig;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PoseState {
    /// Source byte+8c.
    pub flags_raw: u8,
    /// Source byte+8f, including force0x10 and recomputed0x20.
    pub pose_flags_raw: u8,
    /// Source byte+8e.
    pub cache_valid_raw: u8,
    /// Source complete4x4 at+98. Absence is never an identity fallback.
    pub cached_matrix: Option<[f32; 16]>,
}

/// Optional fields model addressed input reads. Unused values are not validated,
/// including all raw transforms and parent matrices on a cache hit.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PoseInputs {
    pub rotation_mode: Option<u8>,
    pub rotation: Option<[f32; 4]>,
    pub scale: Option<[f32; 4]>,
    pub translation: Option<[f32; 3]>,
    pub extra_parent: Option<[f32; 16]>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PoseResult {
    pub matrix: [f32; 16],
    pub recomputed: bool,
}

fn finite(matrix: &[f32]) -> Result<()> {
    ensure!(
        matrix.iter().all(|v| v.is_finite()),
        "nonfinite actor pose input or arithmetic"
    );
    Ok(())
}

fn multiply(a: &[f32; 16], b: &[f32; 16]) -> Result<[f32; 16]> {
    finite(a)?;
    finite(b)?;
    let mut result = [0.; 16];
    for (index, value) in result.iter_mut().enumerate() {
        let column = index / 4;
        let row = index % 4;
        let x = a[row] * b[column * 4];
        let y = a[4 + row].mul_add(b[column * 4 + 1], x);
        let z = a[8 + row].mul_add(b[column * 4 + 2], y);
        *value = a[12 + row].mul_add(b[column * 4 + 3], z);
        finite(&[x, y, z, *value])?;
    }
    Ok(result)
}

/// All raw modes are defined:0 and modes above7 use raw quaternion coefficients,
///1 is axis-angle without axis normalization,2..7 are the six Euler orders.
pub fn rotation_matrix(raw: [f32; 4], mode: u8) -> Result<[f32; 16]> {
    rotation::matrix(raw, mode)
}

/// Resolve one explicit placement, preserving sticky context and source cache
/// conditions. The supplied parent matrix stays unread unless composition uses
/// it. State and context writes commit after a successful finite reconstruction.
pub fn resolve(
    state: &mut PoseState,
    inputs: &PoseInputs,
    incoming_parent: Option<&[f32; 16]>,
    context: &mut u32,
) -> Result<PoseResult> {
    let force = state.pose_flags_raw & 0x10 != 0;
    let flags = state.flags_raw | u8::from(force);
    let recomputed =
        force || state.cache_valid_raw == 0 || *context & 0x80 != 0 || flags & 0x0c != 0;
    let matrix = if !recomputed {
        let cached = state
            .cached_matrix
            .context("actor pose cache is unavailable")?;
        finite(&cached)?;
        cached
    } else if flags & 1 == 0 {
        let matrix = *incoming_parent.context("actor pose parent matrix is unavailable")?;
        finite(&matrix)?;
        matrix
    } else {
        let mode = inputs
            .rotation_mode
            .context("actor pose rotation mode is unavailable")?;
        let rotation = inputs
            .rotation
            .context("actor pose rotation is unavailable")?;
        let mut local = rotation_matrix(rotation, mode)?;
        if flags & 2 != 0 {
            let scale = inputs.scale.context("actor pose scale is unavailable")?;
            finite(&scale)?;
            let mut apply = false;
            for value in scale {
                let difference = value - 1.;
                finite(&[difference])?;
                apply |= difference.abs() >= f32::from_bits(0x3a83_126f);
            }
            if apply {
                let mut diagonal = [0.; 16];
                for axis in 0..4 {
                    diagonal[axis * 5] = scale[axis];
                }
                local = multiply(&local, &diagonal)?;
            }
        }
        let translation = inputs
            .translation
            .context("actor pose translation is unavailable")?;
        finite(&translation)?;
        local[12..15].copy_from_slice(&translation);
        local[15] = 1.;
        if flags & 0x0c != 0 {
            let extra = inputs
                .extra_parent
                .as_ref()
                .context("actor pose extra parent is unavailable")?;
            local = multiply(extra, &local)?;
            if flags & 8 != 0 {
                local = multiply(
                    incoming_parent.context("actor pose parent matrix is unavailable")?,
                    &local,
                )?;
            }
        } else {
            local = multiply(
                incoming_parent.context("actor pose parent matrix is unavailable")?,
                &local,
            )?;
        }
        local
    };
    if recomputed {
        state.cached_matrix = Some(matrix);
        state.cache_valid_raw = 1;
        state.pose_flags_raw |= 0x20;
        *context |= 0x80;
    }
    *context |= u32::from(flags & 0x0f);
    Ok(PoseResult { matrix, recomputed })
}

#[cfg(test)]
#[path = "../tests/collision_actor_pose.rs"]
mod tests;
