//! Current Entity animator line frames, distinct from map placement transposes.
//!
//! Only the upper 3x3 is inverted. The original homogeneous row and translation
//! column are copied. Host reciprocal seeds substitute for Wii estimates; exact
//! original floating-point behavior remains unverified.
use anyhow::{Result, ensure};

fn finite(values: &[f32]) -> Result<()> {
    ensure!(
        values.iter().all(|value| value.is_finite()),
        "nonfinite actor frame input or intermediate"
    );
    Ok(())
}

fn fused_difference(a: f32, b: f32, c: f32, d: f32) -> Result<f32> {
    let tail = c * d;
    let result = a.mul_add(b, -tail);
    finite(&[tail, result])?;
    Ok(result)
}

/// Build the source Entity line helper matrix in column-major storage.
/// Exact-zero determinant uses reciprocal +0, including when determinant is -0.
/// No identity fallback, epsilon singularity test or translation inversion occurs.
/// Consumed nonfinite values and overflowing arithmetic are explicit host errors.
pub fn inverse(matrix: &[f32; 16]) -> Result<[f32; 16]> {
    finite(matrix)?;
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = *matrix;
    let q0 = fused_difference(f, k, g, j)?;
    let q1 = fused_difference(c, j, b, k)?;
    let q2 = fused_difference(g, i, e, k)?;
    let q3 = fused_difference(a, k, c, i)?;
    let q4 = fused_difference(e, j, f, i)?;
    let q5 = fused_difference(b, i, a, j)?;
    let first = q0 * a;
    let second = q4.mul_add(c, first);
    let determinant = q2.mul_add(b, second);
    finite(&[first, second, determinant])?;
    let reciprocal = if determinant == 0. {
        0.
    } else {
        let seed = 1. / determinant;
        // Retain the native negated fused-subtract form, including its zero sign.
        let residual = -seed.mul_add(determinant, -1.);
        let refined = seed.mul_add(residual, seed);
        finite(&[seed, residual, refined])?;
        refined
    };
    // Two Z cofactors use independently rounded products and subtraction. The
    // middle one instead fuses its first product with the rounded second product.
    let bg = b * g;
    let cf = c * f;
    let af = a * f;
    let eb = e * b;
    let z0 = bg - cf;
    let z1 = fused_difference(c, e, a, g)?;
    let z2 = af - eb;
    finite(&[bg, cf, af, eb, z0, z2])?;
    let result = [
        q0 * reciprocal,
        q1 * reciprocal,
        z0 * reciprocal,
        d,
        q2 * reciprocal,
        q3 * reciprocal,
        z1 * reciprocal,
        h,
        q4 * reciprocal,
        q5 * reciprocal,
        z2 * reciprocal,
        l,
        m,
        n,
        o,
        p,
    ];
    finite(&result)?;
    Ok(result)
}

fn multiply(matrix: &[f32; 16], vector: [f32; 4]) -> Result<[f32; 4]> {
    let mut result = [0.; 4];
    for (row, output) in result.iter_mut().enumerate() {
        let x = matrix[row] * vector[0];
        let y = matrix[4 + row].mul_add(vector[1], x);
        let z = matrix[8 + row].mul_add(vector[2], y);
        let w = matrix[12 + row].mul_add(vector[3], z);
        finite(&[x, y, z, w])?;
        *output = w;
    }
    Ok(result)
}

/// Resolve world line values through the CURRENT Entity pose on every call.
/// Subtract its XYZ translation, force relative origin W to zero, and multiply
/// through `inverse`. The original origin W is unused; delta retains all lanes.
/// Output W lanes are retained without a homogeneous divide or canonicalization.
pub fn working(
    world_origin: [f32; 4],
    world_delta: [f32; 4],
    current_pose: &[f32; 16],
) -> Result<([f32; 4], [f32; 4])> {
    let transform = inverse(current_pose)?;
    finite(&world_origin[..3])?;
    finite(&world_delta)?;
    let relative = [
        world_origin[0] - current_pose[12],
        world_origin[1] - current_pose[13],
        world_origin[2] - current_pose[14],
        0.,
    ];
    finite(&relative)?;
    Ok((
        multiply(&transform, relative)?,
        multiply(&transform, world_delta)?,
    ))
}

#[cfg(test)]
#[path = "../tests/collision_actor_frame.rs"]
mod tests;
