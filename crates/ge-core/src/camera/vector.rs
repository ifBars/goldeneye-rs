//! Three-component helpers with the normalization thresholds of each source
//! site. Lengths use exact `sqrt`; the original reciprocal-square-root
//! estimate plus one refinement step is not bit-reproduced.

pub type Vec3 = [f32; 3];

pub(crate) fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub(crate) fn dot(a: Vec3, b: Vec3) -> f32 {
    a[2].mul_add(b[2], a[0] * b[0] + a[1] * b[1])
}

pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn length_squared(a: Vec3) -> f32 {
    dot(a, a)
}

/// Direction normalization: scale by `1/len` only when `len > 1e-5`.
pub(crate) fn normalize_direction(a: Vec3) -> Vec3 {
    let len = length_squared(a).sqrt();
    if len > f32::from_bits(0x3727_c5ac) {
        scale(a, 1.0 / len)
    } else {
        a
    }
}

/// Axis normalization: scale by `1/len` only when `len^2 > 1e-7`.
pub(crate) fn normalize_axis(a: Vec3) -> Vec3 {
    let len_sq = length_squared(a);
    if len_sq > f32::from_bits(0x33d6_bf95) {
        scale(a, 1.0 / len_sq.sqrt())
    } else {
        a
    }
}
