//! Straight lines against the static level, for shots and grenades.
use crate::{mission::MissionContext, world_line::LineSnapshot};
use anyhow::Result;
use ge_core::{
    collision::world::{StoredBounds, select_loaded_world},
    combat::Contact,
};

/// The grenade line's component filter, the only original line caller read.
pub(super) const FILTER_SLOT: u32 = 1;

/// Where a line from `origin` along the unit `direction` first meets the maps
/// of `context` or a solid object placed in them. Characters, moving objects and glass are not tested.
pub(super) fn trace(
    context: &MissionContext,
    origin: [f32; 3],
    direction: [f32; 3],
    length: f32,
) -> Result<Option<Contact>> {
    let maps = context.trigger_maps()?;
    let selected = select_loaded_world(maps.len(), origin, |index| {
        let bits = maps[index].data.descriptor.declared_bounds_bits;
        Ok(StoredBounds {
            minimum: bits[0].map(f32::from_bits),
            maximum: bits[1].map(f32::from_bits),
        })
    })?;
    let line = LineSnapshot {
        origin,
        delta: direction.map(|value| value * length),
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: FILTER_SLOT,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    };
    let level = match selected.map(|index| &maps[index]) {
        Some(map) => {
            crate::world_line::map_contact(map.source, map.data.descriptor.stored_hash, &line)?
        }
        None => None,
    };
    let nearest = [level, context.props().contact(context, &line)?]
        .into_iter()
        .flatten()
        .min_by(|a, b| a.0.total_cmp(&b.0));
    Ok(nearest.map(|(parameter, normal)| Contact {
        distance: parameter * length,
        normal,
    }))
}

/// Whether nothing stands between an eye and the body of a player at `feet`. A
/// level that cannot be read is in nobody's way.
pub(super) fn clear(context: &MissionContext, eye: [f32; 3], feet: [f32; 3]) -> bool {
    let line = [feet[0] - eye[0], feet[1] + 1. - eye[1], feet[2] - eye[2]];
    let length = line.iter().map(|v| v * v).sum::<f32>().sqrt();
    length <= 0.
        || trace(context, eye, line.map(|v| v / length), length)
            .ok()
            .flatten()
            .is_none()
}
