//! The effect each shot starts at a gun's muzzle.
use super::*;

const FLASH_GROUP: usize = 5;
const FLASH_BYTES: usize = 0x54;
/// Every silenced gun starts this row's effects.
const SILENCED_ROW: u32 = 0x4b00_000e;

/// Effect scripts in the guns resource. A shot picks one of three at random.
/// A gun can lack any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MuzzleFlash {
    /// Runtime `+0x194` and `+0x1a0`: playing alone, from the hip and aimed.
    pub alone: [[Option<u32>; 3]; 2],
    /// `+0x1ac` and `+0x1b8`: in split screen.
    pub split: [[Option<u32>; 3]; 2],
}

/// The effects of the first registered row for an inventory key.
pub fn find_muzzle_flash(edb: &Edb, key: u32, maximum_rows: usize) -> Result<Option<MuzzleFlash>> {
    find_inventory(edb, key, maximum_rows)?
        .map(|inventory| read(edb, &inventory, maximum_rows))
        .transpose()
}

/// The effects of a gun with a silencer.
pub fn find_silenced_flash(edb: &Edb, maximum_rows: usize) -> Result<Option<MuzzleFlash>> {
    find_registered(edb, maximum_rows, |primary_key, _| {
        primary_key == SILENCED_ROW
    })?
    .map(|inventory| read(edb, &inventory, maximum_rows))
    .transpose()
}

fn read(edb: &Edb, inventory: &InventoryMetadata, maximum_rows: usize) -> Result<MuzzleFlash> {
    let rows = edb
        .spreadsheet(SHEET)?
        .context("weapon flash sheet absent")?
        .group(
            FLASH_GROUP,
            FLASH_BYTES,
            spreadsheet::Budget {
                group_fields: FLASH_GROUP + 1,
                rows: maximum_rows,
                row_bytes: FLASH_BYTES,
            },
        )?
        .context("weapon flash group absent")?;
    ensure!(
        inventory.source_index < rows.row_count,
        "weapon flash group is short"
    );
    let row = rows.words::<{ FLASH_BYTES / 4 }>(inventory.source_index)?;
    ensure!(
        row[0] == inventory.primary_key,
        "weapon flash row belongs to another weapon"
    );
    let three = |first: usize| {
        std::array::from_fn(|i| Some(row[first + i]).filter(|&script| script != u32::MAX))
    };
    Ok(MuzzleFlash {
        alone: [three(1), three(4)],
        split: [three(7), three(10)],
    })
}

#[cfg(test)]
#[path = "tests/flash.rs"]
mod tests;
