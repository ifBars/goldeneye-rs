//! Closest-point rules used by the physics shape/triangle kernels.
//!
//! `segment_triangle` reconstructs 802d90c0. Its reached helper calls are the
//! segment/segment query 802d65d0 and point/triangle query 802dc330. The source
//! keeps the first candidate on an equal squared distance, so the three edges
//! and two endpoints are visited in a fixed order and replacement is strict.
use super::math::{V, add, cross, dot, finite, scale, sub};
use anyhow::{Result, ensure};

const PARALLEL_TOLERANCE: f32 = f32::from_bits(0x3727_c5ac); // 1e-5
const DEGENERATE_TOLERANCE: f32 = f32::EPSILON;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointTriangleDistance {
    pub squared_distance: f32,
    /// Triangle point = origin + edge0 * parameters[0] + edge1 * parameters[1].
    pub parameters: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentTriangleDistance {
    pub squared_distance: f32,
    /// Segment point = start + direction * segment_parameter.
    pub segment_parameter: f32,
    /// Triangle point = origin + edge0 * parameters[0] + edge1 * parameters[1].
    pub triangle_parameters: [f32; 2],
}

fn squared_length(value: V) -> Result<f32> {
    let squared = dot(value, value).abs();
    ensure!(squared.is_finite(), "collision squared distance overflow");
    Ok(squared)
}

fn point_segment(point: V, start: V, direction: V) -> Result<(f32, f32)> {
    let length_squared = squared_length(direction)?;
    let parameter = if length_squared > 0. {
        (dot(sub(point, start), direction) / length_squared).clamp(0., 1.)
    } else {
        0.
    };
    let delta = sub(point, add(start, scale(direction, parameter)));
    Ok((squared_length(delta)?, parameter))
}

/// 802d65d0. Parameters address points on `start + direction * t`, with both
/// parameters clamped to the closed interval zero through one.
fn segment_segment(start0: V, direction0: V, start1: V, direction1: V) -> Result<(f32, f32, f32)> {
    for value in [start0, direction0, start1, direction1] {
        finite(value)?;
    }
    let difference = sub(start0, start1);
    let a = dot(direction0, direction0);
    let b = dot(direction0, direction1);
    let c = dot(direction1, direction1);
    let d = dot(direction0, difference);
    let e = dot(direction1, difference);
    ensure!(
        [a, b, c, d, e].into_iter().all(f32::is_finite),
        "segment distance coefficient overflow"
    );

    let (mut s, mut t);
    if a <= DEGENERATE_TOLERANCE && c <= DEGENERATE_TOLERANCE {
        s = 0.;
        t = 0.;
    } else if a <= DEGENERATE_TOLERANCE {
        s = 0.;
        t = (e / c).clamp(0., 1.);
    } else if c <= DEGENERATE_TOLERANCE {
        t = 0.;
        s = (-d / a).clamp(0., 1.);
    } else {
        let determinant = a.mul_add(c, -(b * b));
        s = if determinant.abs() >= PARALLEL_TOLERANCE {
            ((b * e - c * d) / determinant).clamp(0., 1.)
        } else {
            0.
        };
        t = (b * s + e) / c;
        if t < 0. {
            t = 0.;
            s = (-d / a).clamp(0., 1.);
        } else if t > 1. {
            t = 1.;
            s = ((b - d) / a).clamp(0., 1.);
        }
    }
    let point0 = add(start0, scale(direction0, s));
    let point1 = add(start1, scale(direction1, t));
    Ok((squared_length(sub(point0, point1))?, s, t))
}

fn degenerate_point_triangle(point: V, origin: V, edges: [V; 2]) -> Result<PointTriangleDistance> {
    let mut best = PointTriangleDistance {
        squared_distance: f32::MAX,
        parameters: [0., 0.],
    };
    // 802d90c0's edge order. Strict replacement preserves the first equal
    // candidate, including duplicate vertices and collapsed edges.
    for (start, direction, parameters) in [
        (origin, edges[0], 0u8),
        (origin, edges[1], 1u8),
        (add(origin, edges[0]), sub(edges[1], edges[0]), 2u8),
    ] {
        let (squared_distance, edge_parameter) = point_segment(point, start, direction)?;
        if squared_distance < best.squared_distance {
            best = PointTriangleDistance {
                squared_distance,
                parameters: match parameters {
                    0 => [edge_parameter, 0.],
                    1 => [0., edge_parameter],
                    _ => [1. - edge_parameter, edge_parameter],
                },
            };
        }
    }
    Ok(best)
}

/// 802dc330. The returned parameters reconstruct the closest triangle point.
pub fn point_triangle(point: V, origin: V, edges: [V; 2]) -> Result<PointTriangleDistance> {
    for value in [point, origin, edges[0], edges[1]] {
        finite(value)?;
    }
    let normal_squared = squared_length(cross(edges[0], edges[1]))?;
    if normal_squared <= DEGENERATE_TOLERANCE {
        return degenerate_point_triangle(point, origin, edges);
    }

    let a = origin;
    let b = add(origin, edges[0]);
    let c = add(origin, edges[1]);
    let ap = sub(point, a);
    let d1 = dot(edges[0], ap);
    let d2 = dot(edges[1], ap);
    let parameters = if d1 <= 0. && d2 <= 0. {
        [0., 0.]
    } else {
        let bp = sub(point, b);
        let d3 = dot(edges[0], bp);
        let d4 = dot(edges[1], bp);
        if d3 >= 0. && d4 <= d3 {
            [1., 0.]
        } else {
            let vc = d1.mul_add(d4, -(d3 * d2));
            if vc <= 0. && d1 >= 0. && d3 <= 0. {
                [d1 / (d1 - d3), 0.]
            } else {
                let cp = sub(point, c);
                let d5 = dot(edges[0], cp);
                let d6 = dot(edges[1], cp);
                if d6 >= 0. && d5 <= d6 {
                    [0., 1.]
                } else {
                    let vb = d5.mul_add(d2, -(d1 * d6));
                    if vb <= 0. && d2 >= 0. && d6 <= 0. {
                        [0., d2 / (d2 - d6)]
                    } else {
                        let va = d3.mul_add(d6, -(d5 * d4));
                        let d43 = d4 - d3;
                        let d56 = d5 - d6;
                        if va <= 0. && d43 >= 0. && d56 >= 0. {
                            let edge_parameter = d43 / (d43 + d56);
                            [1. - edge_parameter, edge_parameter]
                        } else {
                            let inverse = 1. / (va + vb + vc);
                            [vb * inverse, vc * inverse]
                        }
                    }
                }
            }
        }
    };
    let closest = add(
        origin,
        add(
            scale(edges[0], parameters[0]),
            scale(edges[1], parameters[1]),
        ),
    );
    let squared_distance = squared_length(sub(point, closest))?;
    ensure!(
        parameters.into_iter().all(f32::is_finite),
        "point/triangle parameters are nonfinite"
    );
    Ok(PointTriangleDistance {
        squared_distance,
        parameters,
    })
}

fn barycentric(point: V, origin: V, edges: [V; 2]) -> Option<[f32; 2]> {
    let d00 = dot(edges[0], edges[0]);
    let d01 = dot(edges[0], edges[1]);
    let d11 = dot(edges[1], edges[1]);
    let relative = sub(point, origin);
    let d20 = dot(relative, edges[0]);
    let d21 = dot(relative, edges[1]);
    let denominator = d00.mul_add(d11, -(d01 * d01));
    if denominator == 0. || !denominator.is_finite() {
        return None;
    }
    let first = (d11 * d20 - d01 * d21) / denominator;
    let second = (d00 * d21 - d01 * d20) / denominator;
    (first >= 0. && second >= 0. && first + second <= 1.).then_some([first, second])
}

fn update(
    best: &mut SegmentTriangleDistance,
    squared_distance: f32,
    segment_parameter: f32,
    triangle_parameters: [f32; 2],
) {
    if squared_distance < best.squared_distance {
        *best = SegmentTriangleDistance {
            squared_distance,
            segment_parameter,
            triangle_parameters,
        };
    }
}

/// 802d90c0. The nonparallel plane hit is tested first. Otherwise the source
/// checks triangle edges zero, one and two, then segment endpoints zero and
/// one. Equal distances do not replace the earlier candidate.
pub fn segment_triangle(
    start: V,
    direction: V,
    origin: V,
    edges: [V; 2],
) -> Result<SegmentTriangleDistance> {
    for value in [start, direction, origin, edges[0], edges[1]] {
        finite(value)?;
    }
    let normal = cross(edges[0], edges[1]);
    let normal_squared = squared_length(normal)?;
    let direction_squared = squared_length(direction)?;
    let denominator = dot(normal, direction);
    let denominator_squared = denominator * denominator;
    let threshold = normal_squared * (PARALLEL_TOLERANCE * direction_squared);
    ensure!(
        denominator.is_finite() && denominator_squared.is_finite() && threshold.is_finite(),
        "segment/triangle plane test overflow"
    );
    if normal_squared > DEGENERATE_TOLERANCE
        && denominator_squared >= threshold
        && denominator != 0.
    {
        let segment_parameter = dot(normal, sub(origin, start)) / denominator;
        if (0. ..=1.).contains(&segment_parameter) {
            let point = add(start, scale(direction, segment_parameter));
            if let Some(triangle_parameters) = barycentric(point, origin, edges) {
                return Ok(SegmentTriangleDistance {
                    squared_distance: 0.,
                    segment_parameter,
                    triangle_parameters,
                });
            }
        }
    }

    let mut best = SegmentTriangleDistance {
        squared_distance: f32::MAX,
        segment_parameter: 0.,
        triangle_parameters: [0., 0.],
    };
    let edge2_start = add(origin, edges[0]);
    for (edge_start, edge_direction, edge_index) in [
        (origin, edges[0], 0u8),
        (origin, edges[1], 1u8),
        (edge2_start, sub(edges[1], edges[0]), 2u8),
    ] {
        let (squared_distance, segment_parameter, edge_parameter) =
            segment_segment(start, direction, edge_start, edge_direction)?;
        let triangle_parameters = match edge_index {
            0 => [edge_parameter, 0.],
            1 => [0., edge_parameter],
            _ => [1. - edge_parameter, edge_parameter],
        };
        update(
            &mut best,
            squared_distance,
            segment_parameter,
            triangle_parameters,
        );
    }
    for (segment_parameter, point) in [(0., start), (1., add(start, direction))] {
        let candidate = point_triangle(point, origin, edges)?;
        update(
            &mut best,
            candidate.squared_distance,
            segment_parameter,
            candidate.parameters,
        );
    }
    ensure!(
        best.squared_distance.is_finite()
            && best.segment_parameter.is_finite()
            && best.triangle_parameters.into_iter().all(f32::is_finite),
        "segment/triangle result is nonfinite"
    );
    Ok(best)
}

#[cfg(test)]
#[path = "../tests/collision_distance.rs"]
mod tests;
