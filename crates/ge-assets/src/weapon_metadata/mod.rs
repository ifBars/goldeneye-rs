//! Narrow inventory-admission fields from the source guns spreadsheet.
//! Group zero primary registration is separate from group four inventory keys.
use crate::{edb::Edb, spreadsheet};
use anyhow::{Context, Result, ensure};
use std::collections::BTreeMap;
mod combat;
mod default;
mod loadout;
mod sounds;
pub use combat::{
    AccuracyRow, CombatRow, Damage, Mode, Variant, find_combat, find_combat_row,
    find_combat_variant,
};
pub use default::{DefaultMetadata, find_default_inventory, has_alternate_forms};
pub use loadout::{
    LOADOUT_RESOURCE, Loadout, LoadoutGun, MAX_PERKS, SPLIT_SCREEN_LOADOUTS, find_loadout,
};
pub use sounds::{WeaponSounds, weapon_sounds};

pub const RESOURCE: u32 = 0x0109_000f;
pub const SHEET: u32 = 0x1400_001c;

#[derive(Debug, Clone, Copy)]
pub struct InventoryMetadata {
    pub inventory_key: u32,
    pub primary_key: u32,
    pub type_key: u32,
    pub category_key: u32,
    /// 1 for the row of a silenced gun.
    pub byte_8_raw: u8,
    /// 1 for the row of a grenade launcher under a gun.
    pub byte_9_raw: u8,
    pub ammunition_raw: [u32; 2],
    pub source_index: usize,
    pub group_zero_address: usize,
    pub group_four_address: usize,
}

/// Only the groups reached by these fields are read. Other weapon fields and
/// native full-row concatenation belong to their future consumers.
pub fn find_inventory(
    edb: &Edb,
    key: u32,
    maximum_rows: usize,
) -> Result<Option<InventoryMetadata>> {
    find_registered(edb, maximum_rows, |row| row.inventory_key == key)
}

/// The first registered row that is `wanted`.
fn find_registered(
    edb: &Edb,
    maximum_rows: usize,
    wanted: impl Fn(&InventoryMetadata) -> bool,
) -> Result<Option<InventoryMetadata>> {
    ensure!(
        edb.header.hash == RESOURCE && edb.header.version == 263,
        "weapon metadata requires supported guns resource"
    );
    let sheet = edb
        .spreadsheet(SHEET)?
        .context("weapon metadata sheet absent")?;
    let budget = spreadsheet::Budget {
        group_fields: 5,
        rows: maximum_rows,
        row_bytes: 0x44,
    };
    let primary = sheet
        .group(0, 0x44, budget)?
        .context("weapon primary group absent")?;
    let inventory = sheet
        .group(4, 0x24, budget)?
        .context("weapon inventory group absent")?;
    ensure!(
        primary.row_count == inventory.row_count,
        "weapon metadata group row counts differ"
    );
    let mut registered = BTreeMap::new();
    for index in 0..primary.row_count {
        let words = primary.words::<17>(index)?;
        registered.entry(words[0]).or_insert(index);
    }
    for (primary_key, index) in registered {
        let item = inventory.words::<9>(index)?;
        let row = primary.words::<17>(index)?;
        let found = InventoryMetadata {
            inventory_key: item[1],
            primary_key,
            type_key: row[1],
            category_key: row[10],
            byte_8_raw: primary.row(index)?[8],
            byte_9_raw: primary.row(index)?[9],
            ammunition_raw: [item[6], item[7]],
            source_index: index,
            group_zero_address: primary.block_address + 4 + index * 0x44,
            group_four_address: inventory.block_address + 4 + index * 0x24,
        };
        if wanted(&found) {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
