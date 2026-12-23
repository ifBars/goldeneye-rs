//! Euler order-four rotation helpers and quaternion interpolation used by the
//! root-motion sampler and the player locomotion commit, reconstructed from
//! static SJBE52 revision-zero evidence:
//!
//! - scalar sine/cosine `80299050` (also the lane form inside `802a54d0`),
//! - Euler order-four matrix, `802a54d0` case four (`802a5a14`): Ry·Rx·Rz,
//! - Euler order-three matrix, case three (`802a57f0`): Rx·Rz·Ry,
//! - Euler order-four quaternion, `802a9ef0` case four: qy·qx·qz,
//! - quaternion to Euler order four, `8036da60` (its own quaternion matrix
//!   followed by `80341460` case four),
//! - quaternion interpolation `802aa430`.
//!
//! Register order, fused/unfused operations and exact-zero lanes follow the
//! observed sequences. The host `asin`/`atan2` stand in for the runtime library
//! calls and the reciprocal-square-root seed is a host value refined once in
//! source order; both are provisional below the last few ulps. Nothing here is
//! runtime-verified.
use crate::movement::math::newton_rsqrt;
use anyhow::{Result, ensure};

pub type Quaternion = [f32; 4];
pub type Euler = [f32; 4];

/// Same quadrant/polynomial constants as the paired lane form; the scalar
/// routine and the lane routine agree while the quadrant stays exact in f32.
const INVERSE_PI: f32 = f32::from_bits(0x3ea2_f983);
const PI: f32 = f32::from_bits(0x4049_0fdb);
const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);
const MAGIC: f64 = 4_503_599_627_370_496.0;
/// Bound keeping `quadrant +/- 0.5` exact in f32 and `fctiwz` unsaturated.
const MAX_QUADRANT: f64 = 4_194_304.0;

fn nmsub(a: f32, b: f32, c: f32) -> f32 {
    -a.mul_add(b, -c)
}

fn polynomial(t: f32) -> f32 {
    let square = t * t;
    let p = square.mul_add(f32::from_bits(0x362e_9c5b), f32::from_bits(0xb94f_b222));
    let p = square.mul_add(p, f32::from_bits(0x3c08_873e));
    let p = square.mul_add(p, f32::from_bits(0xbe2a_aaa4));
    t.mul_add(square * p, t)
}

/// Source `80299050(angle, &sin, &cos)`. A nonfinite angle or a quadrant beyond
/// the exact-f32 bound is an explicit unsupported input, never a guessed value.
pub fn sin_cos(angle: f32) -> Result<(f32, f32)> {
    ensure!(angle.is_finite(), "unsupported nonfinite rotation angle");
    let absolute = angle.abs();
    let scaled = absolute * INVERSE_PI;
    let quadrant = (f64::from(scaled) + MAGIC) - MAGIC;
    ensure!(
        quadrant <= MAX_QUADRANT,
        "unsupported rotation angle beyond exact quadrant range"
    );
    let quadrant = quadrant as f32;
    let even = (quadrant as i32) & 1 == 0;
    // cr1eq: angle == |angle|, so negative zero counts as nonnegative.
    let nonnegative = angle == absolute;
    let residual = nmsub(quadrant, PI, absolute);
    let offset = if residual >= 0. { 0.5 } else { -0.5 };
    let sine_argument = if even == nonnegative {
        residual
    } else {
        -residual
    };
    let sine = polynomial(sine_argument);
    let cosine_residual = nmsub(quadrant + offset, PI, absolute);
    let cosine_argument = if even != (residual < 0.) {
        -cosine_residual
    } else {
        cosine_residual
    };
    Ok((sine, polynomial(cosine_argument)))
}

#[allow(
    clippy::eq_op,
    reason = "Retain the source paired-register zero construction"
)]
fn source_zero() -> f32 {
    1.0f32 - 1.0f32
}

/// Source `802a5a14`: column-major Ry·Rx·Rz from Euler lanes x, y, z. Lane w
/// of the input is not read.
pub fn euler_order4_matrix(euler: Euler) -> Result<[f32; 16]> {
    let (sx, cx) = sin_cos(euler[0])?;
    let (sy, cy) = sin_cos(euler[1])?;
    let (sz, cz) = sin_cos(euler[2])?;
    let zero = source_zero();
    let sy_sx = sy * sx;
    let cy_sx = cy * sx;
    let zero_sx = zero * sx;
    let matrix = [
        sy_sx.mul_add(sz, cy * cz),
        cx.mul_add(sz, zero * cz),
        cy_sx.mul_add(sz, -sy * cz),
        zero_sx.mul_add(sz, zero * cz),
        nmsub(cy, sz, sy_sx * cz),
        nmsub(zero, sz, cx * cz),
        nmsub(-sy, sz, cy_sx * cz),
        nmsub(zero, sz, zero_sx * cz),
        sy * cx,
        1.0 * -sx,
        cy * cx,
        zero * cx,
        zero,
        zero,
        zero,
        1.0,
    ];
    ensure!(
        matrix.iter().all(|v| v.is_finite()),
        "Euler order-four matrix overflow"
    );
    Ok(matrix)
}

/// Source `802a57f0` (case three of `802a54d0`): column-major Rx·Rz·Ry from
/// Euler lanes x, y, z. Lane w of the input is not read.
pub fn euler_order3_matrix(euler: Euler) -> Result<[f32; 16]> {
    let (sx, cx) = sin_cos(euler[0])?;
    let (sy, cy) = sin_cos(euler[1])?;
    let (sz, cz) = sin_cos(euler[2])?;
    let zero = source_zero();
    let cz_one = 1.0 * cz;
    let cx_sz = cx * sz;
    let sx_sz = sx * sz;
    let zero_sz = zero * sz;
    let matrix = [
        cz_one.mul_add(cy, zero * -sy),
        cx_sz.mul_add(cy, -sx * -sy),
        sx_sz.mul_add(cy, cx * -sy),
        zero_sz.mul_add(cy, zero * -sy),
        1.0 * -sz,
        cx * cz,
        sx * cz,
        zero * cz,
        nmsub(cz_one, -sy, zero * cy),
        nmsub(cx_sz, -sy, -sx * cy),
        nmsub(sx_sz, -sy, cx * cy),
        nmsub(zero_sz, -sy, zero * cy),
        zero,
        zero,
        zero,
        1.0,
    ];
    ensure!(
        matrix.iter().all(|v| v.is_finite()),
        "Euler order-three matrix overflow"
    );
    Ok(matrix)
}

/// Source `802a9ef0` case four: half-angle sine/cosine through `80299050`,
/// then the unfused products of qy·qx·qz. Output lanes are x, y, z, w.
pub fn euler_order4_quaternion(euler: Euler) -> Result<Quaternion> {
    let (sx, cx) = sin_cos(0.5 * euler[0])?;
    let (sy, cy) = sin_cos(0.5 * euler[1])?;
    let (sz, cz) = sin_cos(0.5 * euler[2])?;
    let sx_sy = sx * sy;
    let cy_sx = cy * sx;
    let cx_sy = cx * sy;
    let cx_cy = cx * cy;
    let x = cy_sx * cz + cx_sy * sz;
    let y = cx_sy * cz - cy_sx * sz;
    let z = -(cz * sx_sy) + cx_cy * sz;
    let w = cx_cy * cz + sx_sy * sz;
    Ok([x, y, z, w])
}

/// The quaternion matrix built inside `8036da60` (a different scalar sequence
/// from `802a5360`). Column-major; only the rotation block is consumed later.
pub fn quaternion_matrix_8036da60(q: Quaternion) -> [f32; 16] {
    let [x, y, z, w] = q;
    let (dx, dy, dz) = (x * 2.0, y * 2.0, z * 2.0);
    let (xw, yw, zw) = (dx * w, dy * w, dz * w);
    let (xx, yx, zx) = (dx * x, dy * x, dz * x);
    let (yy, zy) = (dy * y, dz * y);
    let zz = dz * z;
    let zero = source_zero();
    [
        1.0 - (zz + yy),
        yx + zw,
        zx - yw,
        0.0,
        yx - zw,
        1.0 - (zz + xx),
        zy + xw,
        0.0,
        zx + yw,
        zy - xw,
        1.0 - (xx + yy),
        0.0,
        zero,
        zero,
        zero,
        1.0,
    ]
}

fn atan2(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

/// Source `80341460` case four. A NaN pivot takes the first gimbal branch like
/// the original not-less comparison. Lane w is zero.
pub fn matrix_euler_order4(m: &[f32; 16]) -> Euler {
    let pivot = m[9];
    let (x, y, z) = if pivot.partial_cmp(&1.0).is_none_or(|o| o.is_ge()) {
        (-HALF_PI, atan2(-m[4], m[0]), 0.0)
    } else if pivot <= -1.0 {
        (HALF_PI, atan2(m[4], m[0]), 0.0)
    } else {
        let y = atan2(m[8], m[10]);
        let negated = -pivot;
        let x = if negated < -1.0 {
            -HALF_PI
        } else if negated > 1.0 {
            HALF_PI
        } else {
            f64::from(negated).asin() as f32
        };
        (x, y, atan2(m[1], m[5]))
    };
    [x, y, z, 0.0]
}

/// Source `8036da60(q, out, 4)`.
pub fn quaternion_euler_order4(q: Quaternion) -> Euler {
    matrix_euler_order4(&quaternion_matrix_8036da60(q))
}

/// Interpolation constants at `8054e5a0`.
const ACOS: [u32; 8] = [
    0xbaa5_7a2c,
    0x3bda_90c5,
    0xbc8b_fc66,
    0x3cfd_10f8,
    0xbd4d_8392,
    0x3db6_3a9e,
    0x3fc9_0fda,
    0xbe5b_bfca,
];
const SINE: [u32; 5] = [
    0xb2cd_4ca8,
    0x3638_b94f,
    0xb950_0c03,
    0x3c08_8887,
    0xbe2a_aaab,
];
const LINEAR_LIMIT: f32 = f32::from_bits(0x33d6_bf95);

/// Source `802aa430(out, from, to, weight)`. Near-parallel inputs use linear
/// weights; otherwise a polynomial arc cosine and sine. The `from` weight
/// takes the sign of the four-lane dot product; the `to` weight never does.
pub fn interpolate(from: Quaternion, to: Quaternion, weight: f32) -> Quaternion {
    let c = |bits: u32| f32::from_bits(bits);
    let pair = [from[0] * to[0], from[1] * to[1]];
    let pair = [
        from[2].mul_add(to[2], pair[0]),
        from[3].mul_add(to[3], pair[1]),
    ];
    let dot = pair[0] + pair[1];
    let magnitude = dot.abs();
    let mut weights = [1.0 - weight, weight];
    let gap = 1.0 - magnitude;
    if gap.partial_cmp(&LINEAR_LIMIT).is_some_and(|o| o.is_gt()) {
        let sine_squared = nmsub(magnitude, magnitude, 1.0);
        let inverse_sine = newton_rsqrt(sine_squared);
        let root_gap = gap * newton_rsqrt(gap);
        let square = magnitude * magnitude;
        let mut p = c(ACOS[0]).mul_add(magnitude, c(ACOS[1]));
        for bits in &ACOS[2..6] {
            p = p.mul_add(magnitude, c(*bits));
        }
        p = p.mul_add(square, c(ACOS[6]));
        p = c(ACOS[7]).mul_add(magnitude, p);
        let angle = p * root_gap;
        for w in &mut weights {
            let a = *w * angle;
            let a2 = a * a;
            let a4 = a2 * a2;
            let mut s = c(SINE[0]).mul_add(a2, c(SINE[1]));
            s = s.mul_add(a2, c(SINE[2]));
            s = s.mul_add(a2, c(SINE[3]));
            s = s.mul_add(a4, 1.0);
            s = c(SINE[4]).mul_add(a2, s);
            *w = (a * s) * inverse_sine;
        }
    }
    let from_weight = if dot >= 0. { weights[0] } else { -weights[0] };
    std::array::from_fn(|i| from[i].mul_add(from_weight, to[i] * weights[1]))
}

#[cfg(test)]
mod tests;
