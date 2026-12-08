//! Source 802cef90 contact classification and its XZ column test 802ac4b0.
use super::record::{
    CEILING, ContactRecord, ENABLED, FLOOR, INSIDE_COLUMN, TRIANGLE_DOUBLE_SIDED,
    TRIANGLE_STEEP_MASK, TriangleSource, separation_direction,
};
use crate::movement::math::Vec4;
use anyhow::Result;

const WALL_LIMIT: f32 = f32::from_bits(0x3f4c_cccd); // 0.8
const STEEP_FLOOR_LIMIT: f32 = 0.5;

/// Classifies every record in source order. `double_sided` is the caller's
/// second argument (zero from the contact pass), which keeps back-facing
/// records like triangle flag 0x100 does. Records left at flag zero are
/// disabled for the resolver.
pub fn classify(
    records: &mut [ContactRecord],
    double_sided: bool,
    triangles: &mut impl TriangleSource,
) -> Result<()> {
    for record in records.iter_mut() {
        record.flags = 0;
        let n = separation_direction(record);
        let mut normal = record.normal;
        if record.byte_4d != 0 {
            normal = negate(normal);
        }
        let mut h = n;
        // `fcmpo ny, 0.8; bge` then `fcmpo ny, -0.8; ble`: strictly inside
        // the band keeps X/Z, otherwise (including unordered) keeps Y.
        if normal[1] < WALL_LIMIT && normal[1] > -WALL_LIMIT {
            h[1] = 0.;
        } else {
            h[0] = 0.;
            h[2] = 0.;
        }
        let d = h[2].mul_add(normal[2], h[0] * normal[0] + h[1] * normal[1]);
        // `cror eq, gt, eq; bne`: only a non-negative ordered product takes
        // the facing branch.
        if d >= 0. {
            if record.triangle_flags_raw & TRIANGLE_DOUBLE_SIDED == 0 && !double_sided {
                continue;
            }
            normal = negate(normal);
        }
        let limit = if record.triangle_flags_raw & TRIANGLE_STEEP_MASK == TRIANGLE_STEEP_MASK {
            STEEP_FLOOR_LIMIT
        } else {
            WALL_LIMIT
        };
        if normal[1] > limit {
            let corners = triangles.triangle(record)?.world_corners()?;
            if column_contains(record.witness_a, &corners) {
                record.flags |= INSIDE_COLUMN;
            }
            record.flags |= ENABLED | FLOOR;
        } else if normal[1] < -WALL_LIMIT {
            record.flags |= ENABLED | CEILING;
        } else {
            record.flags |= ENABLED;
        }
    }
    Ok(())
}

fn negate(v: Vec4) -> Vec4 {
    v.map(|lane| -lane)
}

/// Source 802ac4b0: whether `point` lies inside the triangle's XZ projection
/// by an odd crossing count, after min/max rejection on both axes.
pub fn column_contains(point: Vec4, corners: &[Vec4; 3]) -> bool {
    let dx = corners.map(|c| c[0] - point[0]);
    let dz = corners.map(|c| c[2] - point[2]);
    if select_min(dx) > 0. || select_max(dx) < 0. {
        return false;
    }
    if select_min(dz) > 0. || select_max(dz) < 0. {
        return false;
    }
    let mut count = 0u32;
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (a, b) = (dz[i], dz[j]);
        let (c, d) = (dx[i], dx[j]);
        let crosses = (a < 0. && b >= 0.) || (a >= 0. && b < 0.);
        if !crosses {
            continue;
        }
        if c >= 0. && d >= 0. {
            count += 1;
        } else if c >= 0. || d >= 0. {
            let denominator = b - a;
            if denominator == 0. {
                continue;
            }
            let x = c - (a * (d - c)) / denominator;
            if x > 0. {
                count += 1;
            }
        }
    }
    count & 1 == 1
}

/// Minimum chosen by the source's `<=` comparison chain (first operand wins
/// ties; an unordered comparison selects the later operand).
fn select_min(v: [f32; 3]) -> f32 {
    if v[0] <= v[1] {
        if v[0] <= v[2] { v[0] } else { v[2] }
    } else if v[1] <= v[2] {
        v[1]
    } else {
        v[2]
    }
}

fn select_max(v: [f32; 3]) -> f32 {
    if v[0] >= v[1] {
        if v[0] >= v[2] { v[0] } else { v[2] }
    } else if v[1] >= v[2] {
        v[1]
    } else {
        v[2]
    }
}
