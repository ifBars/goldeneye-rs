//! Explicit raw type-102 frame decoding, before root bias, format conversion,
//! skin mapping or skeleton commit. Integer frames follow `8029bb00`; direct
//! fractional frames follow `8029ca30`, including its one-pass endpoint search,
//! unfused translation lerp and quaternion interpolation. Clips of up
//! to [`MAXIMUM_FRAMES`] decode alike: segment lengths add up, so nothing in the
//! records caps them at 128. Whether the original treats longer clips apart is not
//! known. Auxiliary channels are not part of this payload: on
//! the supported image its records end with the last bone's rotation, whatever
//! the auxiliary count, so they stay undecoded here. Host f32/FMA ordering
//! follows the source polynomial path; this does not establish native
//! floating-point parity.
pub mod cache;
mod stream;
mod types;
pub use types::{
    Budget, DecodedFractionalFrame, DecodedFrame, Layout, Precision, Rotation, Translation, Work,
};

use crate::animation::rotation::interpolate;
use anyhow::{Context, Result, ensure};
use stream::Stream;

/// A host bound, well above the longest clip seen.
pub const MAXIMUM_FRAMES: u16 = 1024;

pub fn decode(
    payload: &[u8],
    layout: Layout,
    frame: u32,
    requested_mask: [u32; 4],
    budget: Budget,
) -> Result<DecodedFrame> {
    let translations = validate_layout(layout, budget)?;
    ensure!(
        frame < u32::from(layout.frame_count),
        "skeletal frame index is out of range"
    );
    let mut stream = Stream::new(payload, budget)?;
    let mut result = DecodedFrame {
        frame,
        rotations: Vec::new(),
        translations: Vec::new(),
        valid_mask: [0; 4],
        work: Work::default(),
    };
    result
        .rotations
        .try_reserve_exact(usize::from(layout.rotation_count))
        .context("allocating bounded skeletal rotations")?;
    result
        .translations
        .try_reserve_exact(translations)
        .context("allocating bounded skeletal translations")?;
    let t = frame as f32 / f32::from(layout.frame_count);
    let mut powers = [t; 5];
    for i in 1..5 {
        powers[i] = t * powers[i - 1];
    }
    for bone in 0..u16::from(layout.rotation_count) {
        let requested = bit(requested_mask, bone);
        if bit(layout.translation_mask, bone) {
            let mut values = [0; 4];
            for lane in values.iter_mut().take(3) {
                *lane = stream
                    .scalar(frame, powers, requested)?
                    .unwrap_or(0.0)
                    .to_bits();
            }
            values[3] = 1.0f32.to_bits();
            if requested {
                result.translations.push(Translation {
                    bone_index: bone,
                    translation_bits: values,
                });
            }
        }
        let mut values = [0.0; 3];
        for value in &mut values {
            *value = stream.scalar(frame, powers, requested)?.unwrap_or(0.0);
        }
        if requested {
            let (quaternion_bits, precision) = quaternion(values);
            result.rotations.push(Rotation {
                bone_index: bone,
                quaternion_bits,
                precision,
            });
            result.valid_mask[usize::from(bone / 32)] |= 1 << (bone % 32);
        }
    }
    result.work = stream.work();
    Ok(result)
}

/// Source `8029ca30`. The two clamped integer endpoints are evaluated during
/// one ordered stream traversal, then translation is interpolated with the
/// source's separate multiply/add and rotation through `802aa430`.
pub fn decode_fractional(
    payload: &[u8],
    layout: Layout,
    position_bits: u32,
    requested_mask: [u32; 4],
    budget: Budget,
) -> Result<DecodedFractionalFrame> {
    let translations = validate_layout(layout, budget)?;
    let position = f32::from_bits(position_bits);
    ensure!(
        position.is_finite(),
        "unsupported nonfinite skeletal frame position"
    );
    let truncated = position.trunc();
    ensure!(
        truncated >= i32::MIN as f32 && truncated <= i32::MAX as f32,
        "skeletal frame position exceeds source integer range"
    );
    let whole = truncated as i32;
    let last = i32::from(layout.frame_count) - 1;
    let frames = [whole.clamp(0, last), whole.saturating_add(1).clamp(0, last)];
    let frames = [frames[0] as u32, frames[1] as u32];
    let fraction = position - truncated;
    let powers = frames.map(|frame| powers(frame, layout.frame_count));
    let mut stream = Stream::new(payload, budget)?;
    let mut result = DecodedFractionalFrame {
        position_bits,
        rotations: Vec::new(),
        translations: Vec::new(),
        valid_mask: [0; 4],
        work: Work::default(),
    };
    result
        .rotations
        .try_reserve_exact(usize::from(layout.rotation_count))
        .context("allocating bounded skeletal rotations")?;
    result
        .translations
        .try_reserve_exact(translations)
        .context("allocating bounded skeletal translations")?;
    for bone in 0..u16::from(layout.rotation_count) {
        let requested = bit(requested_mask, bone);
        if bit(layout.translation_mask, bone) {
            let mut values = [0; 4];
            for lane in values.iter_mut().take(3) {
                let pair = stream.scalar_pair(frames, powers, requested)?;
                *lane = pair
                    .map(|[a, b]| a + fraction * (b - a))
                    .unwrap_or(0.0)
                    .to_bits();
            }
            values[3] = 1.0f32.to_bits();
            if requested {
                result.translations.push(Translation {
                    bone_index: bone,
                    translation_bits: values,
                });
            }
        }
        let mut endpoints = [[0.0; 3]; 2];
        let [first, second] = &mut endpoints;
        for (first, second) in first.iter_mut().zip(second) {
            if let Some([a, b]) = stream.scalar_pair(frames, powers, requested)? {
                *first = a;
                *second = b;
            }
        }
        if requested {
            let (a, _) = quaternion(endpoints[0]);
            let (b, _) = quaternion(endpoints[1]);
            result.rotations.push(Rotation {
                bone_index: bone,
                quaternion_bits: interpolate(
                    a.map(f32::from_bits),
                    b.map(f32::from_bits),
                    fraction,
                )
                .map(f32::to_bits),
                // Both endpoint reconstruction and the non-linear interpolation
                // can use host approximations of source reciprocal-square-root
                // estimates. Keep the conservative precision boundary.
                precision: Precision::HostSqrtUnverified,
            });
            result.valid_mask[usize::from(bone / 32)] |= 1 << (bone % 32);
        }
    }
    result.work = stream.work();
    Ok(result)
}

fn validate_layout(layout: Layout, budget: Budget) -> Result<usize> {
    ensure!(
        (1..=MAXIMUM_FRAMES).contains(&layout.frame_count),
        "unsupported skeletal frame count; supported range is 1..{MAXIMUM_FRAMES}"
    );
    ensure!(
        layout.rotation_count > 0 && layout.rotation_count <= 128,
        "unsupported skeletal rotation count"
    );
    for bone in u16::from(layout.rotation_count)..128 {
        ensure!(
            !bit(layout.translation_mask, bone),
            "skeletal translation mask exceeds rotation channels"
        );
    }
    let translations = layout
        .translation_mask
        .iter()
        .map(|n| n.count_ones() as usize)
        .sum::<usize>();
    let scalars = (usize::from(layout.rotation_count) + translations)
        .checked_mul(3)
        .context("skeletal scalar count overflow")?;
    ensure!(
        scalars <= budget.scalar_records,
        "skeletal scalar record budget exhausted"
    );
    Ok(translations)
}

fn powers(frame: u32, frame_count: u16) -> [f32; 5] {
    let t = frame as f32 / f32::from(frame_count);
    let mut powers = [t; 5];
    for i in 1..5 {
        powers[i] = t * powers[i - 1];
    }
    powers
}

fn bit(mask: [u32; 4], bone: u16) -> bool {
    mask[usize::from(bone / 32)] & (1 << (bone % 32)) != 0
}

fn quaternion([x, y, packed_z]: [f32; 3]) -> ([u32; 4], Precision) {
    let negative = packed_z >= 2.0;
    let z = if negative { packed_z - 4.0 } else { packed_z };
    // Source paired lanes: x*x and y*y, then z*z + x*x (fused), then
    // lane sum. The temporary fourth lane is positive zero.
    let xx = x * x;
    let yy = y * y;
    let squared = z.mul_add(z, xx) + yy;
    let radicand = 1.0 - squared;
    let (w, precision) = if radicand <= 0.0 {
        (radicand, Precision::ExactBranch)
    } else if radicand <= f32::from_bits(0x3400_0000) {
        (if negative { -0.0f32 } else { 0.0 }, Precision::ExactBranch)
    } else {
        // Deliberately labelled host approximation. Ordinary sqrt is NOT an
        // implementation of PPC frsqrte plus the source's Newton refinement.
        let root = radicand.sqrt();
        (
            if negative { -root } else { root },
            Precision::HostSqrtUnverified,
        )
    };
    (
        [x.to_bits(), y.to_bits(), z.to_bits(), w.to_bits()],
        precision,
    )
}

#[cfg(test)]
#[path = "tests/fixtures.rs"]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
