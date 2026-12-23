//! View up construction (0x8025d590) and the projection hand-off: render
//! camera FOV degrees -> view radians (0x80009870) -> SDK pseudo-degrees and
//! the reflected look-at (0x80293880).
//!
//! The column-major matrix is an adapter for the native renderer: it keeps the
//! source look-at, Z reflection, FOV conversion and clip values, but uses the
//! renderer's right-handed zero-to-one depth mapping instead of GX packets.
use super::CameraUnresolved;
use super::trig::{fast_sincos, wrap_angle};
use super::vector::{Vec3, cross, dot, normalize_axis, sub};

/// Rotate +Y about `normalize(eye - target)` by `wrap(roll + extra_roll)`,
/// unless the handler keeps a fixed up vector.
pub fn build_view_up(eye: Vec3, target: Vec3, roll: f32, extra_roll: f32, fixed_up: bool) -> Vec3 {
    if fixed_up {
        return [0.0, 1.0, 0.0];
    }
    let axis = normalize_axis(sub(eye, target));
    let angle = wrap_angle(roll + extra_roll);
    let (s, c) = fast_sincos(0.5 * angle);
    let [x, y, z] = [axis[0] * s, axis[1] * s, axis[2] * s];
    let w = c;
    let two_x = x + x;
    let two_y = y + y;
    let two_z = z + z;
    let xy = x * two_y;
    let wz = w * two_z;
    let xx_zz = x.mul_add(two_x, z * two_z);
    let up = [xy - wz, 1.0 - xx_zz, y * two_z + two_x * w];
    normalize_axis(up)
}

/// Committed view state (render camera +0x19c view: eye +0x18, target +0x28,
/// up +0x38) plus the render camera FOV (+0x32c, degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraView {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_degrees: f32,
}

/// Explicit projection inputs. The source selects aspect from a platform
/// display flag and viewport; clip values come from initialized data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionInputs {
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    /// Runtime global added to eye and target (zero in fresh BSS).
    pub origin: Vec3,
}

impl ProjectionInputs {
    /// Initialized-data clip values (0.02, 13000) and a zero origin.
    pub fn initial(aspect: f32) -> Self {
        Self {
            aspect,
            near: f32::from_bits(0x3ca3_d70a),
            far: f32::from_bits(0x464b_2000),
            origin: [0.0; 3],
        }
    }
}

/// The view record 0x802cbbf0 writes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewConfig {
    /// +0x00..+0x0c: x, y, width, height.
    pub rect: [f32; 4],
    /// +0x10: half the height over the tangent of half the angle.
    pub focal: f32,
    /// +0x14: vertical field of view in radians.
    pub fov_radians: f32,
}

/// 0x802cbbf0. The tangent is evaluated by the host math library.
pub fn configure_view(rect: [f32; 4], fov_radians: f32) -> ViewConfig {
    let tangent = f64::from(0.5 * fov_radians).tan() as f32;
    let reciprocal = if tangent == 0.0 { 0.0 } else { 1.0 / tangent };
    ViewConfig {
        rect,
        focal: 0.5 * rect[3] * reciprocal,
        fov_radians,
    }
}

const DEGREES_TO_RADIANS: f32 = f32::from_bits(0x3c8e_fa35);

/// Degrees passed to the SDK perspective: the render camera degrees are
/// converted to radians, then back with the source's 3.1459 denominator.
pub fn sdk_fov_degrees(render_fov_degrees: f32) -> f32 {
    let radians = DEGREES_TO_RADIANS * render_fov_degrees;
    (180.0 * radians) / f32::from_bits(0x4049_566d)
}

pub fn sdk_cotangent(sdk_degrees: f32) -> f32 {
    let half = (0.5 * sdk_degrees) * DEGREES_TO_RADIANS;
    let tangent = f64::from(half).tan() as f32;
    1.0 / tangent
}

fn normalize_strict(v: Vec3) -> Result<Vec3, CameraUnresolved> {
    let len = dot(v, v).sqrt();
    if !(len.is_finite() && len > 1e-8) {
        return Err(CameraUnresolved::NonFinite("degenerate view basis"));
    }
    Ok(v.map(|c| c / len))
}

/// Column-major `projection * view` for the native renderer.
pub fn column_major_view_projection(
    view: &CameraView,
    projection: &ProjectionInputs,
) -> Result<[f32; 16], CameraUnresolved> {
    let p = projection;
    let valid = p.aspect.is_finite()
        && p.aspect > 0.0
        && p.near.is_finite()
        && p.far.is_finite()
        && p.near > 0.0
        && p.far > p.near
        && p.origin.iter().all(|v| v.is_finite());
    if !valid {
        return Err(CameraUnresolved::NonFinite("projection inputs"));
    }
    let reflect = |v: Vec3, origin: Vec3| [v[0] + origin[0], v[1] + origin[1], -v[2] + origin[2]];
    let eye = reflect(view.eye, p.origin);
    let target = reflect(view.target, p.origin);
    let up = [view.up[0], view.up[1], -view.up[2]];
    let z = normalize_strict(sub(eye, target))?;
    let x = normalize_strict(cross(up, z))?;
    let y = cross(z, x);
    // Look-at rows, right-multiplied by diag(1, 1, -1).
    let rows = [x, y, z].map(|r| [r[0], r[1], -r[2]]);
    let translation = [-dot(x, eye), -dot(y, eye), -dot(z, eye)];
    let cot = sdk_cotangent(sdk_fov_degrees(view.fov_degrees));
    if !(cot.is_finite() && cot > 0.0) {
        return Err(CameraUnresolved::NonFinite("projection field of view"));
    }
    let depth = p.far / (p.near - p.far);
    let mut out = [0.0f32; 16];
    for col in 0..4 {
        let v: [f32; 3] = if col < 3 {
            [rows[0][col], rows[1][col], rows[2][col]]
        } else {
            translation
        };
        let w = if col < 3 { 0.0 } else { 1.0 };
        out[col * 4] = cot / p.aspect * v[0];
        out[col * 4 + 1] = cot * v[1];
        out[col * 4 + 2] = depth * v[2] + p.near * depth * w;
        out[col * 4 + 3] = -v[2];
    }
    if out.iter().all(|v| v.is_finite()) {
        Ok(out)
    } else {
        Err(CameraUnresolved::NonFinite("view projection"))
    }
}
