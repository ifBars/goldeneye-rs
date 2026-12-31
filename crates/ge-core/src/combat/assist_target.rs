//! Which enemy the controller aim assist reacts to.
use super::Body;

/// Half angle of the cone around the aim line. The original's was read as
/// "roughly 4 degrees"; its exact shape is not confirmed.
const CONE_DEGREES: f32 = 4.;

/// The nearest body near the aim line that `visible` can see, as a point on
/// the body's upright axis. `direction` is unit length.
pub fn assist_target(
    eye: [f32; 3],
    direction: [f32; 3],
    bodies: impl IntoIterator<Item = Body>,
    mut visible: impl FnMut([f32; 3]) -> bool,
) -> Option<[f32; 3]> {
    let level = direction[0].hypot(direction[2]).max(f32::EPSILON);
    let mut near = bodies
        .into_iter()
        .filter_map(|body| {
            let [x, z] = [0, 2].map(|axis| body.feet[axis] - eye[axis]);
            let ground = x.hypot(z);
            // The part of the body level with the aim line, or its nearest end.
            let aimed = eye[1] + direction[1] / level * ground;
            let point = [
                body.feet[0],
                aimed.clamp(body.feet[1], body.feet[1] + body.height),
                body.feet[2],
            ];
            let to: [f32; 3] = std::array::from_fn(|i| point[i] - eye[i]);
            let distance = to.iter().map(|v| v * v).sum::<f32>().sqrt();
            let along: f32 = to.iter().zip(direction).map(|(a, b)| a * b).sum();
            (distance > 0. && along >= distance * CONE_DEGREES.to_radians().cos())
                .then_some((ground, point))
        })
        .collect::<Vec<_>>();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter()
        .map(|(_, point)| point)
        .find(|point| visible(*point))
}
