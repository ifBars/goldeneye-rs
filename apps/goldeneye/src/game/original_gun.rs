//! The guns a player starts with, read from the disc.
use anyhow::{Context, Result, anyhow, bail, ensure};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    weapon_metadata::{self, AccuracyRow, CombatRow, LOADOUT_RESOURCE, Loadout, LoadoutGun, Mode},
    weapon_static::{ARMS_RESOURCE, LoadBudget, WeaponTables},
};
use ge_core::combat::{
    Arsenal, Falloff, FireMode, Gun, GunId, Handling, STAND_IN_PISTOL, Steadiness, WeaponSpec,
};

use crate::{hud::TextSource, mission::resource};

const ROW_LIMIT: usize = 4096;
const RESOURCE_LIMIT: u32 = 16 * 1024 * 1024;
const ARMS_LIMIT: u32 = 64 * 1024 * 1024;
/// Attachment flag of a grenade launcher.
const LAUNCHER: u32 = 0x100;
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
            label: 0,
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
        Rack::load(assets)?.arsenal(loadout)
    }
}

/// Every gun's numbers.
pub(crate) struct Rack {
    guns: Edb,
    arms: Result<Arms>,
}

impl Rack {
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        Ok(Self {
            guns: resource::load(assets, weapon_metadata::RESOURCE, RESOURCE_LIMIT)?,
            arms: arms(assets),
        })
    }

    fn arsenal(&self, loadout: Loadout) -> Result<Arsenal> {
        arsenal(loadout, |row_key| self.row(row_key), |id| self.handling(id))
    }

    /// The inventory key and numbers of the gun with this row key (`4b......`)
    /// or inventory key.
    pub fn gun(&self, key: u32, attachments: u32) -> Result<(u32, WeaponSpec)> {
        let row = if key >> 24 == 0x4b {
            self.row(key)?
        } else {
            weapon_metadata::find_combat(&self.guns, key, ROW_LIMIT)?
        };
        let row = row.context("the guns sheet has no such row")?;
        let id = GunId {
            inventory_key: row.inventory_key,
            attachments,
        };
        Ok((row.inventory_key, spec(&row, self.handling(id))?))
    }

    fn row(&self, row_key: u32) -> Result<Option<CombatRow>> {
        weapon_metadata::find_combat_row(&self.guns, row_key, ROW_LIMIT)
    }

    fn handling(&self, id: GunId) -> Handling {
        self.arms
            .as_ref()
            .map_err(|error| anyhow!("{error:#}"))
            .and_then(|arms| arms.handling(id))
            .unwrap_or_else(|error| {
                eprintln!(
                    "Gun {:#010x} reloads and switches at made-up speeds: {error:#}",
                    id.inventory_key
                );
                HANDLING
            })
    }
}

/// The attachment flag of a silencer.
const SILENCER: u32 = 0x8;

/// Whether a gun's shots stay off the radar. The two rows are the original's;
/// that a silencer attachment does the same is inferred.
pub(super) fn silenced(gun: GunId) -> bool {
    matches!(gun.inventory_key, 0x4b00_0022 | 0x4b00_0048) || gun.attachments & SILENCER != 0
}

/// Whether a gun plays right here, its attachment included. The menu offers a
/// loadout only when both its guns do. Missing are pellets, single-shell
/// reloads, scopes and launchers.
fn plays_right(gun: LoadoutGun) -> bool {
    const GUNS: [u32; 12] = [
        0x4b00_0009, // P99
        0x4b00_000d, // AK-47
        0x4b00_000f, // Hawksman M5A
        0x4b00_0010, // Sigmus 9
        0x4b00_001d, // Anova DP3
        0x4b00_001e, // Wolfe .44
        0x4b00_001f, // Vargen FH-7
        0x4b00_002d, // Torka T3
        0x4b00_002e, // Kunara V
        0x4b00_002f, // Sigmus
        0x4b00_0031, // Strata SV-400
        0x4b00_0037, // Ivana Spec-R
    ];
    // These change no number; their look and sound are missing.
    const REFLEX_SIGHT: u32 = 0x10;
    gun.attachment_flags & !(SILENCER | REFLEX_SIGHT) == 0 && GUNS.contains(&gun.row_key)
}

fn offered(loadout: &Loadout) -> bool {
    plays_right(loadout.main) && loadout.sidearm.is_none_or(plays_right)
}

/// One loadout a split-screen player can pick.
pub struct Choice {
    pub key: u32,
    pub name: String,
    pub guns: Arsenal,
}

/// The original menu's loadouts whose guns all play right, in its order. One
/// that cannot be read is reported and left out.
pub fn choices(assets: &mut GameAssets) -> Result<Vec<Choice>> {
    let table = resource::load(assets, LOADOUT_RESOURCE, RESOURCE_LIMIT)?;
    let text = assets.load_edb("o_text.edb")?;
    let rack = Rack::load(assets)?;
    let choice = |key| -> Result<Option<Choice>> {
        let loadout =
            weapon_metadata::find_loadout(&table, key, ROW_LIMIT)?.context("the row is absent")?;
        let name = text
            .units(loadout.label)?
            .context("the loadout has no name")?;
        let choice = Choice {
            key,
            name: String::from_utf16(&name)?,
            guns: rack.arsenal(loadout)?,
        };
        // Checked last, so that a run reports every row it cannot read.
        Ok(offered(&loadout).then_some(choice))
    };
    Ok(weapon_metadata::SPLIT_SCREEN_LOADOUTS
        .filter_map(|key| {
            choice(key)
                .inspect_err(|error| eprintln!("loadout {key:08x} is not offered: {error:#}"))
                .ok()?
        })
        .collect())
}

/// The arm animations, which time reloads and switches.
struct Arms {
    animations: Edb,
    tables: WeaponTables,
}

fn arms(assets: &mut GameAssets) -> Result<Arms> {
    Ok(Arms {
        animations: resource::load(assets, ARMS_RESOURCE, ARMS_LIMIT)?,
        tables: weapon_tables(assets)?,
    })
}

pub(crate) fn weapon_tables(assets: &mut GameAssets) -> Result<WeaponTables> {
    assets.disc.weapon_tables(LoadBudget {
        max_dol_bytes: 16 * 1024 * 1024,
        retained_data_bytes: 512 * 1024,
        registry_keys: 1024,
    })
}

/// Whether a gun moves as one with a grenade launcher.
pub(crate) fn has_launcher(gun: GunId) -> bool {
    gun.attachments & LAUNCHER != 0
}

impl Arms {
    fn handling(&self, gun: GunId) -> Result<Handling> {
        let launcher = has_launcher(gun);
        let times = self
            .tables
            .arm_times(&self.animations, gun.inventory_key, launcher)?;
        Ok(Handling {
            load: times.loaded,
            reload: times.reloaded,
            lower: times.lowered,
            raise: times.raised,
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

fn arsenal(
    loadout: Loadout,
    find: impl Fn(u32) -> Result<Option<CombatRow>>,
    handling: impl Fn(GunId) -> Handling,
) -> Result<Arsenal> {
    let guns = std::iter::once(loadout.main)
        .chain(loadout.sidearm)
        .map(|gun| {
            let row = find(gun.row_key)?
                .with_context(|| format!("the guns sheet has no row {:#010x}", gun.row_key))?;
            let id = GunId {
                inventory_key: row.inventory_key,
                attachments: gun.attachment_flags,
            };
            let spec = spec(&row, handling(id))
                .with_context(|| format!("gun {:#010x} is unusable", gun.row_key))?;
            Gun::full(id, spec)
        })
        .collect::<Result<_>>()?;
    Arsenal::new(guns)
}

/// The row's multiplayer numbers.
fn spec(row: &CombatRow, handling: Handling) -> Result<WeaponSpec> {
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
        handling,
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
