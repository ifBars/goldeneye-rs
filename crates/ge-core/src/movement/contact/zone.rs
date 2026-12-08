//! Source 8032ac70: the zone word the physics step stores at item+0x164.
use crate::collision::world::{MapBsp, StoredBounds, select_loaded_world};
use anyhow::{Result, ensure};

/// Returned when no world or no map resolves; item+0x164 then holds 0xffff.
pub const NO_ZONE: u32 = 0xffff_0000;

/// What the selected world slot resolves to.
pub enum WorldMap<'a> {
    /// Null world pointer in the manager's array.
    NoWorld,
    /// The world's resource handle (world +0x1c, resolved by 802ed690) gave no
    /// map entry, or the entry's map word was zero.
    NoMap,
    /// A resolved map: the world's +0x348 word and its BSP. A zero relative BSP
    /// pointer is passed as null by the source; the host reports it as an error.
    Map {
        world_tag: u32,
        bsp: Option<&'a MapBsp>,
    },
}

/// Loaded-world view of collision manager 805f4ccc (+0x1c count, +0x20 array).
pub trait ZoneWorlds {
    fn count(&self) -> usize;
    /// Stored bounds at world +0x2c.
    fn bounds(&mut self, index: usize) -> Result<StoredBounds>;
    fn map(&mut self, index: usize) -> Result<WorldMap<'_>>;
}

/// Zone word for `point`; `node_budget` is a host traversal bound only.
pub fn zone_word(worlds: &mut impl ZoneWorlds, point: [f32; 3], node_budget: usize) -> Result<u32> {
    let count = worlds.count();
    let Some(index) = select_loaded_world(count, point, |i| worlds.bounds(i))? else {
        return Ok(NO_ZONE);
    };
    match worlds.map(index)? {
        WorldMap::NoWorld | WorldMap::NoMap => Ok(NO_ZONE),
        WorldMap::Map { world_tag, bsp } => {
            let bsp =
                bsp.ok_or_else(|| anyhow::anyhow!("selected world map has a null BSP pointer"))?;
            let hit = bsp.zone_at(point, node_budget)?;
            ensure!(
                hit.zone <= 0x8000,
                "BSP zone outside the signed child range"
            );
            Ok(((world_tag & 0xff) << 24) | ((hit.zone as u32 & 0xff) << 16))
        }
    }
}

/// The halfword the step stores at item+0x164 (`srwi 16`, `sth`).
pub fn item_zone_half(word: u32) -> u16 {
    (word >> 16) as u16
}
