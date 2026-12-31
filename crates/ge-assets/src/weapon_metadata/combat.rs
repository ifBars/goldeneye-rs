//! The firing numbers of one weapon row.
//!
//! The runtime concatenates the sheet's groups into one row, and every group
//! after zero drops its leading key word: group one (single player) starts at
//! runtime `+0x44`, group two (multiplayer) at `+0xc4` and group four at
//! `+0x174`. The groups' sizes add up to exactly the runtime row; the loader's
//! own copy has not been traced.
use super::*;
use anyhow::bail;

const NORMAL_BYTES: usize = 0x84;

/// Damage by distance. Full health is 100.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damage {
    pub near: f32,
    pub near_distance: f32,
    pub far_distance: f32,
    pub far: f32,
}

/// Accuracy numbers of one stance, in percent and seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccuracyRow {
    pub still: f32,
    pub moving: f32,
    pub kick: f32,
    pub recovery_seconds: f32,
    pub settle_seconds: f32,
}

/// Field names give runtime row offsets, single player before multiplayer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatRow {
    pub inventory_key: u32,
    /// `+0x0d`: rounds in a full magazine.
    pub magazine: u8,
    /// `+0x0e`: full magazines carried as reserve.
    pub reserve_magazines: u8,
    /// `+0x0f` is above zero: reloads go in one round at a time.
    pub loads_single_rounds: bool,
    /// `+0x10`.
    pub rounds_per_second: f32,
    /// `+0x14`, in units per second.
    pub projectile_speed: f32,
    /// `+0x40`, in seconds.
    pub projectile_life: f32,
    /// `+0x3c`: a float, the spread of a shotgun's pellets. Raw because other
    /// guns do not use it.
    pub pellet_spread_raw: u32,
    /// `+0x28..=+0x34`: the firing modes the weapon offers, as raw words. It
    /// starts in the first.
    pub modes_raw: [u32; 4],
    /// `+0x44..=+0x50`.
    pub single_player: Damage,
    /// `+0xc4..=+0xd0`.
    pub multiplayer: Damage,
    /// `+0xd4..=+0xe4`: accuracy from the hip in multiplayer.
    pub multiplayer_hip: AccuracyRow,
    /// `+0xe8..=+0xf8`: accuracy while aiming in multiplayer.
    pub multiplayer_aimed: AccuracyRow,
    /// `+0xfc`: multiplies the still and moving accuracy of a crouched player.
    pub multiplayer_crouched_accuracy: f32,
    /// `+0x110`: view angle while aiming in multiplayer, in degrees.
    pub multiplayer_aimed_view: f32,
    /// `+0x188` and `+0x18c`: the ammunition items' inventory keys.
    pub reserve_key: u32,
    pub magazine_key: u32,
}

/// A firing mode a weapon row can offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Semi,
    Automatic,
    Burst(u8),
    Launcher,
}

impl CombatRow {
    /// The modes in the order the fire-mode button takes, starting mode first.
    pub fn modes(&self) -> Result<Vec<Mode>> {
        self.modes_raw
            .into_iter()
            .take_while(|raw| !matches!(*raw, 0 | u32::MAX))
            .map(|raw| {
                Ok(match raw {
                    0x4b10_0001 => Mode::Semi,
                    0x4b10_0002 => Mode::Automatic,
                    0x4b10_0003 => Mode::Burst(3),
                    0x4b10_0004 => Mode::Burst(5),
                    0x4b10_0005 => Mode::Launcher,
                    raw => bail!("unknown weapon firing mode {raw:#010x}"),
                })
            })
            .collect()
    }
}

/// The first registered row for an inventory key.
pub fn find_combat(edb: &Edb, key: u32, maximum_rows: usize) -> Result<Option<CombatRow>> {
    find_inventory(edb, key, maximum_rows)?
        .map(|inventory| read(edb, &inventory, maximum_rows))
        .transpose()
}

/// The registered row with this primary key (`4bxxxxxx`).
pub fn find_combat_row(edb: &Edb, row_key: u32, maximum_rows: usize) -> Result<Option<CombatRow>> {
    find_registered(edb, maximum_rows, |row| row.primary_key == row_key)?
        .map(|inventory| read(edb, &inventory, maximum_rows))
        .transpose()
}

/// A row that replaces a gun's own while it has an attachment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Silenced,
    /// What the grenade launcher under the gun fires.
    Launcher,
}

/// The first registered row of this kind for an inventory key, as the original
/// picks it (`8014b300`).
pub fn find_combat_variant(
    edb: &Edb,
    key: u32,
    variant: Variant,
    maximum_rows: usize,
) -> Result<Option<CombatRow>> {
    find_registered(edb, maximum_rows, |row| {
        let marked = match variant {
            Variant::Silenced => row.byte_8_raw,
            Variant::Launcher => row.byte_9_raw,
        };
        row.inventory_key == key && marked == 1
    })?
    .map(|inventory| read(edb, &inventory, maximum_rows))
    .transpose()
}

fn read(edb: &Edb, inventory: &InventoryMetadata, maximum_rows: usize) -> Result<CombatRow> {
    let sheet = edb
        .spreadsheet(SHEET)?
        .context("weapon combat sheet absent")?;
    let budget = spreadsheet::Budget {
        group_fields: 3,
        rows: maximum_rows,
        row_bytes: NORMAL_BYTES,
    };
    let index = inventory.source_index;
    let primary = sheet
        .group(0, 0x44, budget)?
        .context("weapon combat primary group absent")?;
    let words = primary.words::<17>(index)?;
    let normal = |group: usize| -> Result<[u32; NORMAL_BYTES / 4]> {
        let rows = sheet
            .group(group, NORMAL_BYTES, budget)?
            .with_context(|| format!("weapon combat group {group} absent"))?;
        ensure!(
            rows.row_count == primary.row_count,
            "weapon combat group row counts differ"
        );
        let row = rows.words::<33>(index)?;
        ensure!(
            row[0] == inventory.primary_key,
            "weapon combat group {group} row belongs to another weapon"
        );
        Ok(row)
    };
    let damage = |row: &[u32]| {
        let [near, near_distance, far_distance, far] =
            [1, 2, 3, 4].map(|at| f32::from_bits(row[at]));
        Damage {
            near,
            near_distance,
            far_distance,
            far,
        }
    };
    let multiplayer = normal(2)?;
    // Runtime `+0xc4` is the first word after the group's key.
    let at = |offset: usize| f32::from_bits(multiplayer[1 + (offset - 0xc4) / 4]);
    let accuracy = |first: usize| {
        let [still, moving, kick, recovery_seconds, settle_seconds] =
            std::array::from_fn(|i| at(first + i * 4));
        AccuracyRow {
            still,
            moving,
            kick,
            recovery_seconds,
            settle_seconds,
        }
    };
    let row = CombatRow {
        inventory_key: inventory.inventory_key,
        magazine: primary.row(index)?[0x0d],
        reserve_magazines: primary.row(index)?[0x0e],
        loads_single_rounds: primary.row(index)?[0x0f] > 0,
        rounds_per_second: f32::from_bits(words[0x10 / 4]),
        projectile_speed: f32::from_bits(words[0x14 / 4]),
        projectile_life: f32::from_bits(words[0x40 / 4]),
        pellet_spread_raw: words[0x3c / 4],
        modes_raw: std::array::from_fn(|at| words[0x28 / 4 + at]),
        single_player: damage(&normal(1)?),
        multiplayer: damage(&multiplayer),
        multiplayer_hip: accuracy(0xd4),
        multiplayer_aimed: accuracy(0xe8),
        multiplayer_crouched_accuracy: at(0xfc),
        multiplayer_aimed_view: at(0x110),
        reserve_key: inventory.ammunition_raw[0],
        magazine_key: inventory.ammunition_raw[1],
    };
    let sets = [row.single_player, row.multiplayer];
    ensure!(
        [
            row.rounds_per_second,
            row.projectile_speed,
            row.projectile_life,
            row.multiplayer_aimed_view,
            row.multiplayer_crouched_accuracy
        ]
        .into_iter()
        .chain(sets.into_iter().flat_map(|set| [
            set.near,
            set.near_distance,
            set.far_distance,
            set.far
        ]))
        .chain(
            [row.multiplayer_hip, row.multiplayer_aimed]
                .into_iter()
                .flat_map(|set| [
                    set.still,
                    set.moving,
                    set.kick,
                    set.recovery_seconds,
                    set.settle_seconds,
                ])
        )
        .all(|value| value.is_finite() && value >= 0.),
        "weapon combat row holds unusable numbers"
    );
    Ok(row)
}

#[cfg(test)]
#[path = "tests/combat.rs"]
mod tests;
