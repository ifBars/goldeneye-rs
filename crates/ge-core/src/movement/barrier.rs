//! Closed doors in a player's way.
//!
//! The original's door panels carry collision of their own. This is a host
//! stand-in: an upright box the player's body cannot enter, applied to the
//! position after the level's own contacts.
use crate::combat::Board;

/// Where a body that moved from `from` to `to` ends up in front of `barrier`.
/// It keeps the part of its motion along the face it met. A body already
/// inside, such as one a door closed on, moves freely.
pub fn hold(barrier: &Board, radius: f32, height: f32, from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    if to[1] >= barrier.high[1] || to[1] + height <= barrier.low[1] {
        return to;
    }
    // Entry and exit along the motion, for the axis the body enters last.
    let (mut entry, mut exit, mut face) = (f32::NEG_INFINITY, f32::INFINITY, None);
    for axis in [0, 2] {
        let low = barrier.low[axis] - radius;
        let high = barrier.high[axis] + radius;
        let step = to[axis] - from[axis];
        if step == 0. {
            if from[axis] <= low || from[axis] >= high {
                return to;
            }
            continue;
        }
        let near = if step > 0. { low } else { high };
        let far = if step > 0. { high } else { low };
        let reached = (near - from[axis]) / step;
        if reached > entry {
            (entry, face) = (reached, Some((axis, near)));
        }
        exit = exit.min((far - from[axis]) / step);
    }
    let mut held = to;
    if let Some((axis, near)) = face
        && (0. ..=1.).contains(&entry)
        && entry < exit
    {
        held[axis] = near;
    }
    held
}
