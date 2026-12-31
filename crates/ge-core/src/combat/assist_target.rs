//! Which enemy the controller aim assist reacts to.
use super::Body;

/// How far from a body's surface the aim line may pass, as a share of the
/// distance along it: about 3 cm at 10 units.
const CONE_SLOPE: f32 = 0.0028;

/// Why no enemy counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoTarget {
    /// The aim line passes every body by.
    Aside,
    /// The aim is on a body that cannot be seen.
    Hidden,
}

/// The nearest body on the aim line, or a few centimetres off it, that `visible`
/// can see, as a point on
/// the body's upright axis. `direction` is unit length.
pub fn assist_target(
    eye: [f32; 3],
    direction: [f32; 3],
    bodies: impl IntoIterator<Item = Body>,
    mut visible: impl FnMut([f32; 3]) -> bool,
) -> Result<[f32; 3], NoTarget> {
    let mut near = bodies
        .into_iter()
        .filter_map(|body| {
            let low = body.feet[1] + body.radius;
            let high = (body.feet[1] + body.height - body.radius).max(low);
            // The point of the upright axis nearest the aim line.
            let level = direction[0] * direction[0] + direction[2] * direction[2];
            let [x, z] = [0, 2].map(|axis| body.feet[axis] - eye[axis]);
            let across = (x * direction[0] + z * direction[2]) / level.max(f32::EPSILON);
            let height = (eye[1] + across * direction[1]).clamp(low, high);
            let point = [body.feet[0], height, body.feet[2]];
            let to: [f32; 3] = std::array::from_fn(|i| point[i] - eye[i]);
            let along: f32 = to.iter().zip(direction).map(|(a, b)| a * b).sum();
            let square: f32 = to.iter().map(|v| v * v).sum();
            let aside = (square - along * along).max(0.).sqrt() - body.radius;
            (along > 0. && aside <= along * CONE_SLOPE).then_some((along, point))
        })
        .collect::<Vec<_>>();
    if near.is_empty() {
        return Err(NoTarget::Aside);
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter()
        .map(|(_, point)| point)
        .find(|point| visible(*point))
        .ok_or(NoTarget::Hidden)
}
