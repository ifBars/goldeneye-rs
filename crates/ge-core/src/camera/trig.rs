//! Range-reduced polynomial sine/cosine and angle wrapping used by the
//! camera path. Coefficients and reduction order follow the static source;
//! the paired-single cosine path is modelled from the scalar sequence and its
//! bit parity is unverified.

use std::cmp::Ordering;

pub(crate) const PI: f32 = f32::from_bits(0x4049_0fdb);
pub(crate) const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);
pub(crate) const TWO_PI: f32 = f32::from_bits(0x40c9_0fdb);
pub(crate) const FOUR_PI: f32 = f32::from_bits(0x4149_0fdb);
const TWO_PI_WIDE: f64 = f64::from_bits(0x4019_21fb_6000_0000);
const INV_PI: f32 = f32::from_bits(0x3ea2_f983);
const C1: f32 = f32::from_bits(0xbe2a_aaa4);
const C2: f32 = f32::from_bits(0x3c08_873e);
const C3: f32 = f32::from_bits(0xb94f_b222);
const C4: f32 = f32::from_bits(0x362e_9c5b);

/// Truncating float-to-int conversion with saturation; NaN maps to i32::MIN.
fn to_int_parity_odd(n: f32) -> bool {
    let k = if n.is_nan() {
        i32::MIN
    } else if n >= 2_147_483_648.0 {
        i32::MAX
    } else if n < -2_147_483_648.0 {
        i32::MIN
    } else {
        n as i32
    };
    k & 1 != 0
}

fn polynomial(r: f32) -> f32 {
    let s = r * r;
    let p = s.mul_add(C4, C3);
    let p = s.mul_add(p, C2);
    let p = s.mul_add(p, C1);
    r.mul_add(s * p, r)
}

fn reduce(x: f32) -> (f32, f32, bool) {
    let a = x.abs();
    let n = (a * INV_PI).round_ties_even();
    let r = (-n).mul_add(PI, a);
    (r, n, to_int_parity_odd(n))
}

/// Scalar sine (0x80298f40).
pub fn fast_sin(x: f32) -> f32 {
    let (r, _, odd) = reduce(x);
    let nonnegative = x == x.abs();
    let r = if !odd == nonnegative { r } else { -r };
    polynomial(r)
}

/// Scalar cosine (0x80298fc0): the sine sequence on `x + pi/2`.
pub fn fast_cos(x: f32) -> f32 {
    fast_sin(x + HALF_PI)
}

/// Paired sine/cosine (0x80299050 and its inline paired-single copies).
/// The cosine reduces against `n +/- 0.5` instead of shifting the input.
pub fn fast_sincos(x: f32) -> (f32, f32) {
    let a = x.abs();
    let (r, n, odd) = reduce(x);
    let nonnegative = x == a;
    let offset = if r >= 0.0 { 0.5 } else { -0.5 };
    let sine = polynomial(if !odd == nonnegative { r } else { -r });
    let n2 = n + offset;
    let r2 = (-n2).mul_add(PI, a);
    let negate = !odd ^ (r < 0.0);
    let cosine = polynomial(if negate { -r2 } else { r2 });
    (sine, cosine)
}

/// True when `a < b` or the comparison is unordered (a NaN operand).
pub(crate) fn below_or_unordered(a: f32, b: f32) -> bool {
    !matches!(a.partial_cmp(&b), Some(Ordering::Greater | Ordering::Equal))
}

/// Angle wrap (0x80016310): values with `|a| >= pi` take a wide `fmod`
/// against 2*pi, then one further 2*pi correction keyed on the input sign.
pub fn wrap_angle(angle: f32) -> f32 {
    if below_or_unordered(angle.abs(), PI) {
        return angle;
    }
    let reduced = (f64::from(angle) % TWO_PI_WIDE) as f32;
    if below_or_unordered(reduced.abs(), PI) {
        return reduced;
    }
    if angle >= 0.0 {
        reduced - TWO_PI
    } else {
        TWO_PI + reduced
    }
}

pub(crate) fn atan2_wide(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

pub(crate) fn acos_wide(x: f32) -> f32 {
    f64::from(x).acos() as f32
}
