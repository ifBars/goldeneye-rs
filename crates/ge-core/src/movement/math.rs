//! Small f32 helpers shared by the movement rules. Lane order and fused/unfused
//! operation choice follow the observed paired-single sequences.

pub type Vec4 = [f32; 4];

pub const ZERO: Vec4 = [0.; 4];

pub fn add(a: Vec4, b: Vec4) -> Vec4 {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn scale(a: Vec4, s: f32) -> Vec4 {
    a.map(|v| v * s)
}

/// Source reciprocal-dt guard: exact `0.0 == dt` selects zero, otherwise one
/// ordinary division. No epsilon.
pub fn reciprocal_or_zero(dt: f32) -> f32 {
    if dt == 0. { 0. } else { 1. / dt }
}

/// Column-major matrix times a 4-lane vector: the first column product rounds,
/// columns one to three are fused in order (ps_muls0, then ps_madds*).
pub fn transform(columns: &[f32; 16], v: Vec4) -> Vec4 {
    std::array::from_fn(|row| {
        let first = columns[row] * v[0];
        let second = columns[4 + row].mul_add(v[1], first);
        let third = columns[8 + row].mul_add(v[2], second);
        columns[12 + row].mul_add(v[3], third)
    })
}

/// `x * rsqrt(x)` with one Newton refinement in the source order:
/// `e + (1 - x*e*e) * (0.5*e)`, then a product with `x`. The seed is a host
/// reciprocal square root; the Broadway `frsqrte` estimate bits are not
/// reproduced, so results are provisional below the last few ulps.
pub fn newton_length(squared: f32) -> f32 {
    newton_rsqrt(squared) * squared
}

/// The refined reciprocal square root alone, as used by normalizations.
pub fn newton_rsqrt(squared: f32) -> f32 {
    let seed = 1. / squared.sqrt();
    let half_seed = seed * 0.5;
    let residual = -(squared.mul_add(seed * seed, -1.));
    residual.mul_add(half_seed, seed)
}

/// Observed f32 pi and the f32-rounded 2*pi used by both the f32 comparisons
/// and the widened f64 fmod divisor.
pub const PI: f32 = f32::from_bits(0x4049_0fdb);
pub const TWO_PI: f32 = f32::from_bits(0x40c9_0fdb);

/// Source angle wrap for one Euler lane. A NaN input is not `< pi`, so it takes
/// the fmod path exactly like the original comparison.
pub fn wrap_angle(value: f32) -> f32 {
    if value.abs() < PI {
        return value;
    }
    let reduced = ((value as f64) % (TWO_PI as f64)) as f32;
    if reduced.abs() < PI {
        reduced
    } else if value >= 0. {
        reduced - TWO_PI
    } else {
        TWO_PI + reduced
    }
}

/// Source `bge`-style branch after `fcmpo`: true when `a >= b` or the pair is
/// unordered (a NaN operand clears the less-than bit).
pub fn not_less(a: f32, b: f32) -> bool {
    a.partial_cmp(&b).is_none_or(|order| order.is_ge())
}

/// True when `a < b` or the pair is unordered.
pub fn not_at_least(a: f32, b: f32) -> bool {
    a.partial_cmp(&b).is_none_or(|order| order.is_lt())
}
