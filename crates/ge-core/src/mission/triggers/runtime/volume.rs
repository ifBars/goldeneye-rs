//! Shared point-inside-trigger test.

use std::cmp::Ordering;

use super::{Halt, Pending, flags, kinds::Cx};
use crate::mission::triggers::TriggerId;

/// Squared 3D distance with the original's operation grouping: the two
/// horizontal squares are summed first, then `dz * dz` is added with one
/// rounding. The fourth position word is ignored. Whether the original
/// paired-single add is fused is unverified.
pub fn distance_squared(position: [f32; 3], point: [f32; 3]) -> f32 {
    let dx = position[0] - point[0];
    let dy = position[1] - point[1];
    let dz = position[2] - point[2];
    dz.mul_add(dz, dx * dx + dy * dy)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Inside {
    Outside,
    /// Inside, with the squared distance the original reports.
    Inside {
        distance_squared: f32,
    },
}

impl Cx<'_> {
    /// Gates run in source order: radius², room visibility (unless the header
    /// skips it), then the shape gate when a shape selector is present. NaN
    /// distances are outside.
    pub fn inside(&mut self, id: TriggerId) -> Result<Inside, Halt> {
        let point = self
            .host
            .reference_point()
            .ok_or_else(|| Halt::unavailable(id, "trigger reference point"))?;
        let node = self.graph.node(id);
        let radius_squared = node.radius_squared_bits.ok_or(Halt {
            trigger: id,
            reason: Pending::NotDerived("radius squared"),
        })?;
        let position = node.position();
        let (header, property, room, attached) =
            (node.header, node.property_mask, node.room, node.attached);
        let distance = distance_squared(position, point);
        // Inside only for an ordered `<=`; NaN on either side is outside.
        if !matches!(
            distance.partial_cmp(&f32::from_bits(radius_squared)),
            Some(Ordering::Less | Ordering::Equal)
        ) {
            return Ok(Inside::Outside);
        }
        if header & flags::header::SKIP_ROOM_GATE == 0 {
            let visible = self
                .host
                .room_visible(id, room, attached)
                .ok_or_else(|| Halt::unavailable(id, "room visibility"))?;
            if !visible {
                return Ok(Inside::Outside);
            }
        }
        if property & flags::property::SHAPE != 0 {
            let contained = self
                .host
                .shape_contains(id, point)
                .ok_or_else(|| Halt::unavailable(id, "trigger shape gate"))?;
            if !contained {
                return Ok(Inside::Outside);
            }
        }
        Ok(Inside::Inside {
            distance_squared: distance,
        })
    }
}
