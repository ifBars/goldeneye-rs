//! The guns a player starts with, read from the disc.
use anyhow::{Context, Result, bail, ensure};
use ge_assets::{
    resource::GameAssets,
    weapon_metadata::{self, AccuracyRow, CombatRow, LOADOUT_RESOURCE, Loadout, LoadoutGun, Mode},
};
use ge_core::combat::{
    Arsenal, Falloff, FireMode, Gun, GunId, Handling, STAND_IN_PISTOL, Steadiness, WeaponSpec,
};

use crate::mission::resource;

const ROW_LIMIT: usize = 4096;
const RESOURCE_LIMIT: u32 = 16 * 1024 * 1024;
/// Health in the sheet's damage unit; `ge_core::combat` counts in fractions.
const FULL_HEALTH: f32 = 100.;
/// Authored, for guns whose arm animations cannot be read.
const HANDLING: Handling = Handling {
    load: 1.5,
    reload: 2.,
    lower: 0.6,
    raise: 0.5,
};

/// The loadout a new profile starts with.
const DEFAULT_LOADOUT: u32 = 0x7d09_001f;

/// What a player starts a mission with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum StartingGuns {
    P99,
    Sigmus9,
    Ak47,
    Wolfe44,
    /// The main gun and sidearm of a new profile's multiplayer loadout.
    Loadout,
}

impl StartingGuns {
    /// Reads the guns, each with a full magazine and reserve. Clone the result
    /// for every spawn.
    pub fn load(self, assets: &mut GameAssets) -> Result<Arsenal> {
        let single = |row_key| Loadout {
            main: LoadoutGun {
                row_key,
                attachment_flags: 0,
            },
            sidearm: None,
        };
        let loadout = match self {
            Self::P99 => single(0x4b00_0009),
            Self::Sigmus9 => single(0x4b00_0010),
            Self::Ak47 => single(0x4b00_000d),
            Self::Wolfe44 => single(0x4b00_001e),
            Self::Loadout => {
                let table = resource::load(assets, LOADOUT_RESOURCE, RESOURCE_LIMIT)?;
                weapon_metadata::find_loadout(&table, DEFAULT_LOADOUT, ROW_LIMIT)?
                    .context("the default loadout is absent")?
            }
        };
        let guns = resource::load(assets, weapon_metadata::RESOURCE, RESOURCE_LIMIT)?;
        arsenal(loadout, |row_key| {
            weapon_metadata::find_combat_row(&guns, row_key, ROW_LIMIT)
        })
    }
}

/// A made-up pistol, for when the disc's guns cannot be read.
pub fn stand_in() -> Result<Arsenal> {
    let id = GunId {
        inventory_key: 0,
        attachments: 0,
    };
    Arsenal::new(vec![Gun::full(id, STAND_IN_PISTOL)?])
}

fn arsenal(loadout: Loadout, find: impl Fn(u32) -> Result<Option<CombatRow>>) -> Result<Arsenal> {
    let guns = std::iter::once(loadout.main)
        .chain(loadout.sidearm)
        .map(|gun| {
            let row = find(gun.row_key)?
                .with_context(|| format!("the guns sheet has no row {:#010x}", gun.row_key))?;
            let id = GunId {
                inventory_key: row.inventory_key,
                attachments: gun.attachment_flags,
            };
            let spec =
                spec(&row).with_context(|| format!("gun {:#010x} is unusable", gun.row_key))?;
            Gun::full(id, spec)
        })
        .collect::<Result<_>>()?;
    Arsenal::new(guns)
}

/// The row's multiplayer numbers.
fn spec(row: &CombatRow) -> Result<WeaponSpec> {
    ensure!(row.rounds_per_second > 0., "weapon has no rate of fire");
    let mode = match row.first_mode()?.context("weapon has no firing mode")? {
        Mode::Semi => FireMode::Semi,
        Mode::Automatic => FireMode::Automatic,
        Mode::Burst(rounds) => FireMode::Burst(rounds.into()),
        Mode::Launcher => bail!("launchers are not supported"),
    };
    let damage = row.multiplayer;
    Ok(WeaponSpec {
        damage: Falloff {
            near: damage.near / FULL_HEALTH,
            near_distance: damage.near_distance,
            far_distance: damage.far_distance,
            far: damage.far / FULL_HEALTH,
        },
        magazine: row.magazine.into(),
        reserve: u32::from(row.magazine) * u32::from(row.reserve_magazines),
        shot_interval: 1. / row.rounds_per_second,
        handling: HANDLING,
        range: row.projectile_speed * row.projectile_life,
        mode,
        aimed_view: row.multiplayer_aimed_view,
        hip: steadiness(row.multiplayer_hip),
        aimed: steadiness(row.multiplayer_aimed),
        crouched_accuracy: row.multiplayer_crouched_accuracy,
    })
}

fn steadiness(row: AccuracyRow) -> Steadiness {
    Steadiness {
        still: row.still / 100.,
        moving: row.moving / 100.,
        kick: row.kick / 100.,
        recovery_seconds: row.recovery_seconds,
        settle_seconds: row.settle_seconds,
    }
}

#[cfg(test)]
#[path = "tests/original_gun.rs"]
mod tests;
