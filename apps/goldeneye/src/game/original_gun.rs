//! The guns a player starts with, read from the disc.
use anyhow::{Context, Result, anyhow, ensure};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    weapon_metadata::{self, AccuracyRow, CombatRow, LOADOUT_RESOURCE, Loadout, LoadoutGun, Mode},
    weapon_static::{ARMS_RESOURCE, LoadBudget, ReloadTimes, WeaponTables},
};
use ge_core::combat::{
    Arsenal, Falloff, FireMode, Flight, Gun, GunId, Handling, Pellets, Perks, STAND_IN_PISTOL,
    Shells, Steadiness, WeaponSpec,
};

use crate::mission::resource;

const ROW_LIMIT: usize = 4096;
const RESOURCE_LIMIT: u32 = 16 * 1024 * 1024;
const ARMS_LIMIT: u32 = 64 * 1024 * 1024;
/// Attachment flags. The laser pointer, 0x40, changes no number we know of.
const SILENCER: u32 = 0x8;
const REFLEX: u32 = 0x10;
const ACOG: u32 = 0x20;
const THERMAL: u32 = 0x80;
const LAUNCHER: u32 = 0x100;
/// The PT-9 Interdictus and the Masterton M-557. What marks a shotgun in its
/// row is not known.
const SHOTGUNS: [u32; 2] = [0x0200_0935, 0x0200_0936];
/// The MJR-409, whose rounds fly straight and explode.
const ROCKETS: u32 = 0x0200_0828;
/// The original's bullets in one shell, and degrees in one unit of spread.
const SHELL_PELLETS: u32 = 5;
const SPREAD_DEGREES: f32 = 0.225;
/// Guns with a scope picture: the WA2000 and the Toros AV-400.
const SCOPED: [u32; 2] = [0x0200_048b, 0x0200_0939];
/// A silencer swaps the gun's row for a weaker one: the Anova DP3's and the
/// WA2000's.
const SILENCED: [(u32, u32); 2] = [(0x4b00_001d, 0x4b00_0022), (0x4b00_001c, 0x4b00_0048)];
/// The rows of the launchers under four rifles: the AK-47, the Kallos-TT9, the
/// Anova DP3 and the Terralite III.
const LAUNCHERS: [(u32, u32); 4] = [
    (0x4b00_000d, 0x4b00_0024),
    (0x4b00_0036, 0x4b00_004a),
    (0x4b00_001d, 0x4b00_0025),
    (0x4b00_0012, 0x4b00_004b),
];
/// How fast a launched grenade falls, in units per second squared.
const LAUNCHER_DROP: f32 = 9.81;
/// Both sights on a gun raise its accuracy and lower the loss by this.
const SIGHT_ACCURACY: f32 = 1.03;
/// Health in the sheet's damage unit; `ge_core::combat` counts in fractions.
const FULL_HEALTH: f32 = 100.;
/// Authored, for guns whose arm animations cannot be read.
const HANDLING: Handling = Handling {
    load: 1.5,
    reload: 2.,
    lower: 0.6,
    raise: 0.5,
    shells: None,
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
            perks: [None; weapon_metadata::MAX_PERKS],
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
        let rack = Rack::load(assets)?;
        arsenal(
            loadout,
            |row_key| rack.row(row_key),
            |id, loading| rack.handling(id, loading),
        )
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
        Ok((
            row.inventory_key,
            spec(&row, self.handling(id, Loading::of(&row)))?,
        ))
    }

    fn row(&self, row_key: u32) -> Result<Option<CombatRow>> {
        weapon_metadata::find_combat_row(&self.guns, row_key, ROW_LIMIT)
    }

    fn handling(&self, id: GunId, loading: Loading) -> Handling {
        self.arms
            .as_ref()
            .map_err(|error| anyhow!("{error:#}"))
            .and_then(|arms| arms.handling(id, loading))
            .unwrap_or_else(|error| {
                eprintln!(
                    "Gun {:#010x} reloads and switches at made-up speeds: {error:#}",
                    id.inventory_key
                );
                HANDLING
            })
    }
}

/// What a gun's arms do to load it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Loading {
    Magazine,
    Shells,
    /// A grenade into the launcher under a rifle.
    Launcher,
}

impl Loading {
    fn of(row: &CombatRow) -> Self {
        if row.loads_single_rounds {
            Self::Shells
        } else {
            Self::Magazine
        }
    }
}

/// The arm animations, which time reloads and switches.
struct Arms {
    animations: Edb,
    tables: WeaponTables,
}

fn arms(assets: &mut GameAssets) -> Result<Arms> {
    Ok(Arms {
        animations: resource::load(assets, ARMS_RESOURCE, ARMS_LIMIT)?,
        tables: assets.disc.weapon_tables(LoadBudget {
            max_dol_bytes: 16 * 1024 * 1024,
            retained_data_bytes: 512 * 1024,
            registry_keys: 1024,
        })?,
    })
}

impl Arms {
    fn handling(&self, gun: GunId, loading: Loading) -> Result<Handling> {
        let launcher = gun.attachments & LAUNCHER != 0;
        let times = self.tables.arm_times(
            &self.animations,
            gun.inventory_key,
            launcher,
            loading == Loading::Shells,
        )?;
        let reload = if loading == Loading::Launcher {
            self.tables
                .launcher_reload(&self.animations, gun.inventory_key)?
        } else {
            times.reload
        };
        let (load, reload, shells) = match reload {
            ReloadTimes::Magazine { loaded, finished } => (loaded, finished, None),
            ReloadTimes::Shells(shell) => (
                shell.started + shell.loaded,
                shell.started + shell.next + shell.finished,
                Some(Shells {
                    start: shell.started,
                    load: shell.loaded,
                    next: shell.next,
                    finish: shell.finished,
                }),
            ),
        };
        Ok(Handling {
            load,
            reload,
            lower: times.lowered,
            raise: times.raised,
            shells,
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
    handling: impl Fn(GunId, Loading) -> Handling,
) -> Result<Arsenal> {
    let guns = std::iter::once(loadout.main)
        .chain(loadout.sidearm)
        .map(|gun| {
            let sight = Sight::of(gun.attachment_flags);
            let other = |rows: &[(u32, u32)], what: &str| {
                rows.iter()
                    .find(|(plain, _)| *plain == gun.row_key)
                    .map(|(_, other)| *other)
                    .with_context(|| format!("gun {:#010x} has no {what} row", gun.row_key))
            };
            let read = |row_key: u32| {
                find(row_key)?.with_context(|| format!("the guns sheet has no row {row_key:#010x}"))
            };
            let silenced = (gun.attachment_flags & SILENCER != 0)
                .then(|| other(&SILENCED, "silenced"))
                .transpose()
                .unwrap_or_else(|error| {
                    eprintln!("{error:#} we know of, so it keeps its own numbers");
                    None
                });
            let row = read(silenced.unwrap_or(gun.row_key))?;
            let id = GunId {
                inventory_key: row.inventory_key,
                attachments: gun.attachment_flags,
            };
            let spec = spec(&row, handling(id, Loading::of(&row)))
                .with_context(|| format!("gun {:#010x} is unusable", gun.row_key))?;
            let launcher = (gun.attachment_flags & LAUNCHER != 0)
                .then(|| {
                    let row = read(other(&LAUNCHERS, "launcher")?)?;
                    launcher(&row, handling(id, Loading::Launcher))
                })
                .transpose()?;
            Gun::full(id, sight.map_or(spec, |sight| sight.applied(spec)))?
                .with_modes(modes(&row)?, launcher)
        })
        .collect::<Result<_>>()?;
    Ok(Arsenal::new(guns)?.with_perks(perks(&loadout)))
}

/// The perks that change a number. The others are gadgets and grenades, which
/// do not exist yet.
fn perks(loadout: &Loadout) -> Perks {
    let has = |key| loadout.perks.contains(&Some(key));
    Perks {
        hi_cap_magazine: has(0x7d06_0002),
        heavy_hitter: has(0x7d06_0006),
        reactive_armor: has(0x7d06_0007),
        speed_loader: has(0x7d06_0008),
        light_foot: has(0x7d06_0009),
        snap_shot: has(0x7d06_000b),
        bio_booster: has(0x7d06_000e),
    }
}

/// A sight on a gun that narrows the aimed view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sight {
    Reflex,
    Acog,
}

impl Sight {
    fn of(attachments: u32) -> Option<Self> {
        if attachments & REFLEX != 0 {
            Some(Self::Reflex)
        } else if attachments & ACOG != 0 {
            Some(Self::Acog)
        } else {
            None
        }
    }

    fn applied(self, spec: WeaponSpec) -> WeaponSpec {
        let view = match self {
            Self::Reflex => 0.9,
            Self::Acog => 0.78,
        };
        let steadier = |numbers: Steadiness| Steadiness {
            still: (numbers.still * SIGHT_ACCURACY).min(1.),
            moving: (numbers.moving * SIGHT_ACCURACY).min(1.),
            kick: numbers.kick / SIGHT_ACCURACY,
            ..numbers
        };
        WeaponSpec {
            aimed_view: spec.aimed_view * view,
            hip: steadier(spec.hip),
            aimed: steadier(spec.aimed),
            ..spec
        }
    }
}

/// Whether aiming this gun shows the scope picture instead of the gun.
pub fn scoped(gun: GunId) -> bool {
    SCOPED.contains(&gun.inventory_key) || gun.attachments & THERMAL != 0
}

/// The gun's own firing modes. The launcher mode needs the attachment.
fn modes(row: &CombatRow) -> Result<Vec<FireMode>> {
    let modes = row.modes()?.into_iter().filter_map(|mode| match mode {
        Mode::Semi => Some(FireMode::Semi),
        Mode::Automatic => Some(FireMode::Automatic),
        Mode::Burst(rounds) => Some(FireMode::Burst(rounds.into())),
        Mode::Launcher => None,
    });
    Ok(modes.collect())
}

/// The numbers of a launcher's own row.
fn launcher(row: &CombatRow, handling: Handling) -> Result<WeaponSpec> {
    let flight = Flight {
        speed: row.projectile_speed,
        drop: LAUNCHER_DROP,
        life: row.projectile_life,
    };
    Ok(WeaponSpec {
        flight: Some(flight),
        pellets: Pellets::ONE,
        ..numbers(row, FireMode::Semi, handling)?
    })
}

/// The row's multiplayer numbers.
fn spec(row: &CombatRow, handling: Handling) -> Result<WeaponSpec> {
    let mode = *modes(row)?.first().context("weapon has no firing mode")?;
    numbers(row, mode, handling)
}

fn numbers(row: &CombatRow, mode: FireMode, handling: Handling) -> Result<WeaponSpec> {
    ensure!(row.rounds_per_second > 0., "weapon has no rate of fire");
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
        pellets: pellets(row)?,
        flight: (row.inventory_key == ROCKETS).then_some(Flight {
            speed: row.projectile_speed,
            drop: 0.,
            life: row.projectile_life,
        }),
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

fn pellets(row: &CombatRow) -> Result<Pellets> {
    if !SHOTGUNS.contains(&row.inventory_key) {
        return Ok(Pellets::ONE);
    }
    let spread = f32::from_bits(row.pellet_spread_raw);
    let degrees = spread * SPREAD_DEGREES;
    ensure!(
        (0.1..=45.).contains(&degrees),
        "shotgun spread {spread} is not usable"
    );
    Ok(Pellets {
        count: SHELL_PELLETS,
        cone: degrees.to_radians(),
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
