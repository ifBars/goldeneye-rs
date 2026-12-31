//! Keeps two local players from walking through each other. A native stand-in:
//! the original's contact between player items is not reconstructed.
use ge_core::movement::contact::shape::PhysicsShape;

/// How fast bodies that already overlap drift apart, in metres per second.
/// Authored.
const PART_SPEED: f32 = 1.5;
/// Below this the direction between two bodies means nothing.
const COINCIDENT: f32 = 1e-3;

/// Where a body that moved from `before` to `after` may stand beside another
/// one at `other`. All three are the feet. Only the horizontal place changes.
///
/// Walls are resolved after this, so nobody is pushed through one. Moving away
/// is always allowed, so nobody gets stuck. From the very same spot there is no
/// direction to part in, so the one who `yields` goes toward positive x.
pub(super) fn keep_apart(
    before: [f32; 3],
    after: [f32; 3],
    other: [f32; 3],
    shape: &PhysicsShape,
    seconds: f32,
    yields: bool,
) -> [f32; 3] {
    let PhysicsShape::Capsule {
        segment, radius, ..
    } = *shape
    else {
        return after;
    };
    let height = segment[1].abs() + 2. * radius;
    if (after[1] - other[1]).abs() >= height {
        return after;
    }
    let offset = |from: [f32; 3]| [from[0] - other[0], from[2] - other[2]];
    let ([x, z], [old_x, old_z]) = (offset(after), offset(before));
    let (distance, old) = (x.hypot(z), old_x.hypot(old_z));
    let least = 2. * radius;
    if distance >= least {
        return after;
    }
    if distance < COINCIDENT {
        let push = if yields { PART_SPEED * seconds } else { 0. };
        return [after[0] + push, after[1], after[2]];
    }
    let allowed = least.min(old + PART_SPEED * seconds).max(distance);
    let scale = allowed / distance;
    [other[0] + x * scale, after[1], other[2] + z * scale]
}

#[cfg(test)]
#[path = "tests/bodies.rs"]
mod tests;
