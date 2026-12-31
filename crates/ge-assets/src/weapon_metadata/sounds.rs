//! Sound references of the guns sheet's group six.
use super::*;

const GROUP: usize = 6;
const ROW_BYTES: usize = 0x68;
const ROW_WORDS: usize = ROW_BYTES / 4;
/// Resource class of a sound bank.
const BANK_CLASS: u32 = 0x2d50;
/// The source's "no sound" word.
const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WeaponSounds {
    /// The weapon's own bank, for sounds no level bank holds.
    pub bank: Option<u32>,
    /// Played together when either player fires in split screen.
    pub split_screen_shot: Vec<u32>,
    pub dry_fire: Option<u32>,
    /// One sound for a whole reload, which the source uses for enemies. A
    /// player's reload sounds are events of its animation script.
    pub simple_reload: Option<u32>,
    pub weapon_pickup: Option<u32>,
    pub ammunition_pickup: Option<u32>,
}

impl WeaponSounds {
    pub fn all(&self) -> impl Iterator<Item = u32> + '_ {
        let single = [
            self.dry_fire,
            self.simple_reload,
            self.weapon_pickup,
            self.ammunition_pickup,
        ];
        let shot = self.split_screen_shot.iter().copied();
        shot.chain(single.into_iter().flatten())
    }
}

/// Every weapon's sounds, by primary and by inventory key.
pub fn weapon_sounds(edb: &Edb, maximum_rows: usize) -> Result<BTreeMap<u32, WeaponSounds>> {
    ensure!(
        edb.header.hash == RESOURCE && edb.header.version == 263,
        "weapon sounds require the supported guns resource"
    );
    let sheet = edb
        .spreadsheet(SHEET)?
        .context("weapon metadata sheet absent")?;
    from_sheet(&sheet, maximum_rows)
}

fn from_sheet(
    sheet: &spreadsheet::Spreadsheet<'_>,
    maximum_rows: usize,
) -> Result<BTreeMap<u32, WeaponSounds>> {
    let budget = spreadsheet::Budget {
        group_fields: GROUP + 1,
        rows: maximum_rows,
        row_bytes: ROW_BYTES,
    };
    let primary = sheet
        .group(0, 0x44, budget)?
        .context("weapon primary group absent")?;
    let inventory = sheet
        .group(4, 0x24, budget)?
        .context("weapon inventory group absent")?;
    let sounds = sheet
        .group(GROUP, ROW_BYTES, budget)?
        .context("weapon sound group absent")?;
    ensure!(
        primary.row_count == inventory.row_count && primary.row_count == sounds.row_count,
        "weapon sound group row counts differ"
    );
    let mut weapons = BTreeMap::new();
    for index in 0..sounds.row_count {
        let words = sounds.words::<ROW_WORDS>(index)?;
        let at = |offset: usize| Some(words[offset / 4]).filter(|&sound| sound != NONE);
        let entry = WeaponSounds {
            bank: at(0x64).filter(|bank| bank >> 16 == BANK_CLASS),
            split_screen_shot: [0x14, 0x18, 0x1c].into_iter().filter_map(at).collect(),
            dry_fire: at(0x2c),
            simple_reload: at(0x58),
            weapon_pickup: at(0x5c),
            ammunition_pickup: at(0x60),
        };
        let keys = [
            primary.words::<17>(index)?[0],
            inventory.words::<9>(index)?[1],
        ];
        for key in keys {
            weapons.entry(key).or_insert_with(|| entry.clone());
        }
    }
    Ok(weapons)
}

#[cfg(test)]
#[path = "tests/sounds.rs"]
mod tests;
