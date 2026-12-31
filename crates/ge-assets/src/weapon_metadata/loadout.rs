//! The guns a multiplayer loadout grants on a spawn.
use crate::{edb::Edb, spreadsheet};
use anyhow::{Context, Result, bail, ensure};

pub const LOADOUT_RESOURCE: u32 = 0x0109_003c;
pub const LOADOUT_SHEET: u32 = 0x1400_0038;
/// Perks in one loadout.
pub const MAX_PERKS: usize = 3;
/// The ready-made loadouts of the split-screen menu, in its order.
pub const SPLIT_SCREEN_LOADOUTS: std::ops::RangeInclusive<u32> = 0x7d09_001f..=0x7d09_002d;
const ROW_BYTES: usize = 0x28;

/// One granted gun, with a full magazine and reserve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadoutGun {
    /// The gun's key in the guns sheet's primary group.
    pub row_key: u32,
    /// The gun flag of its attachment, zero without one.
    pub attachment_flags: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loadout {
    /// `+0x04`: text token of the line a menu shows, both guns included.
    pub label: u32,
    /// `+0x08` and `+0x1c`: granted first and in hand.
    pub main: LoadoutGun,
    /// `+0x0c` and `+0x20`.
    pub sidearm: Option<LoadoutGun>,
    /// Keys of the perks it names, found by their prefix.
    pub perks: [Option<u32>; MAX_PERKS],
}

pub fn find_loadout(edb: &Edb, key: u32, maximum_rows: usize) -> Result<Option<Loadout>> {
    ensure!(
        edb.header.hash == LOADOUT_RESOURCE,
        "loadouts require the multiplayer settings resource"
    );
    let rows = edb
        .spreadsheet(LOADOUT_SHEET)?
        .context("loadout sheet absent")?
        .group(
            0,
            ROW_BYTES,
            spreadsheet::Budget {
                group_fields: 1,
                rows: maximum_rows,
                row_bytes: ROW_BYTES,
            },
        )?
        .context("loadout group absent")?;
    for index in 0..rows.row_count {
        let row = rows.words::<{ ROW_BYTES / 4 }>(index)?;
        if row[0] != key {
            continue;
        }
        return Ok(Some(Loadout {
            label: row[1],
            main: gun(row[2], row[7])?.context("loadout has no main gun")?,
            sidearm: gun(row[3], row[8])?,
            perks: perks(&row)?,
        }));
    }
    Ok(None)
}

fn perks(row: &[u32]) -> Result<[Option<u32>; MAX_PERKS]> {
    let mut named = row.iter().copied().filter(|word| word >> 16 == 0x7d06);
    let perks = std::array::from_fn(|_| named.next());
    ensure!(named.next().is_none(), "loadout names too many perks");
    Ok(perks)
}

fn gun(row_key: u32, attachment: u32) -> Result<Option<LoadoutGun>> {
    if row_key == u32::MAX {
        return Ok(None);
    }
    ensure!(
        row_key >> 24 == 0x4b,
        "loadout gun {row_key:#010x} is not a weapon row"
    );
    let attachment_flags = match attachment {
        u32::MAX | 0x7d07_0001 => 0,
        0x7d07_0002 => 0x8,
        0x7d07_0003 => 0x80,
        0x7d07_0004 => 0x10,
        0x7d07_0005 => 0x40,
        0x7d07_0006 => 0x100,
        0x7d07_0007 => 0x20,
        other => bail!("unknown loadout attachment {other:#010x}"),
    };
    Ok(Some(LoadoutGun {
        row_key,
        attachment_flags,
    }))
}

#[cfg(test)]
#[path = "tests/loadout.rs"]
mod tests;
