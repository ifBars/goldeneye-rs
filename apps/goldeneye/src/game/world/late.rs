//! Inputs the late loader phases read from the mission owners.
use anyhow::{Result, ensure};

use crate::{game::world_hooks::loader::PortalPolygons, mission::MissionContext};

/// The last activated map's portal polygons. `None` when no map is activated;
/// `Some(None)` when its portals cannot be decoded.
pub(super) fn last_map_portals(context: &MissionContext) -> Result<Option<Option<PortalPolygons>>> {
    let Some(map) = context
        .trigger_maps()?
        .into_iter()
        .rfind(|map| map.flags[2] != 0)
    else {
        return Ok(None);
    };
    let decode = || -> Result<PortalPolygons> {
        let query = map
            .source
            .map_portal_query(map.data.descriptor.stored_hash)?;
        let count = query.portal_count()?;
        ensure!(count <= 4096, "portal audit budget exceeded");
        (0..count)
            .map(|index| Ok(query.shape(i16::try_from(index)?)?.vertices().to_vec()))
            .collect()
    };
    Ok(Some(decode().ok()))
}
