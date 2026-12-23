//! Distance from a probe point to a portal polygon, for the phase-22
//! degenerate-portal audit. The source (0x802f3c80) takes the closest of the
//! polygon's fan triangles from its first vertex. Only an exact zero changes
//! anything, a diagnostic message; this is a host computation of that distance,
//! not a reproduction of the source arithmetic.

type Point = [f64; 3];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn along(a: Point, direction: Point, t: f64) -> Point {
    [
        a[0] + direction[0] * t,
        a[1] + direction[1] * t,
        a[2] + direction[2] * t,
    ]
}
fn segment(p: Point, a: Point, b: Point) -> Point {
    let edge = sub(b, a);
    let length = dot(edge, edge);
    let t = if length > 0.0 {
        (dot(sub(p, a), edge) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    along(a, edge, t)
}
fn triangle(p: Point, a: Point, b: Point, c: Point) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d00, d01, d11) = (dot(ab, ab), dot(ab, ac), dot(ac, ac));
    let (d20, d21) = (dot(ap, ab), dot(ap, ac));
    let denominator = d00 * d11 - d01 * d01;
    if denominator > 0.0 {
        let v = (d11 * d20 - d01 * d21) / denominator;
        let w = (d00 * d21 - d01 * d20) / denominator;
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
            let inside = along(along(a, ab, v), ac, w);
            let offset = sub(p, inside);
            return dot(offset, offset).sqrt();
        }
    }
    [(a, b), (b, c), (c, a)]
        .into_iter()
        .map(|(from, to)| {
            let offset = sub(p, segment(p, from, to));
            dot(offset, offset).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// `None` for fewer than three vertices or a non-finite input.
pub fn portal_distance(vertices: &[[f32; 3]], point: [f32; 3]) -> Option<f32> {
    let finite = |v: &[f32; 3]| v.iter().all(|lane| lane.is_finite());
    if vertices.len() < 3 || !finite(&point) || !vertices.iter().all(finite) {
        return None;
    }
    let wide = |v: [f32; 3]| v.map(f64::from);
    let p = wide(point);
    let first = wide(vertices[0]);
    let distance = vertices[1..]
        .windows(2)
        .map(|pair| triangle(p, first, wide(pair[0]), wide(pair[1])))
        .fold(f64::INFINITY, f64::min);
    Some(distance as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUAD: [[f32; 3]; 4] = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];

    #[test]
    fn faces_edges_and_corners() {
        assert_eq!(portal_distance(&QUAD, [1.5, 0.5, 3.0]), Some(3.0));
        assert_eq!(portal_distance(&QUAD, [0.5, 1.5, -2.0]), Some(2.0));
        assert_eq!(portal_distance(&QUAD, [4.0, 1.0, 0.0]), Some(2.0));
        assert_eq!(portal_distance(&QUAD, [5.0, 6.0, 0.0]), Some(5.0));
        assert_eq!(portal_distance(&QUAD, [1.0, 1.0, 0.0]), Some(0.0));
    }

    #[test]
    fn degenerate_and_unsupported_inputs() {
        let line = [[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        assert_eq!(portal_distance(&line, [1.0, 4.0, 0.0]), Some(4.0));
        assert_eq!(portal_distance(&QUAD[..2], [0.0; 3]), None);
        assert_eq!(portal_distance(&QUAD, [f32::NAN, 0.0, 0.0]), None);
    }
}
