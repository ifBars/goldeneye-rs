//! The guns a player starts with, read from the disc.
use anyhow::{Context, Result, anyhow, ensure};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    weapon_metadata::{
        self, AccuracyRow, CombatRow, Damage, LOADOUT_RESOURCE, Loadout, LoadoutGun, Mode, Variant,
    },
    weapon_static::{ARMS_RESOURCE, LoadBudget, ReloadTimes, WeaponTables},
};
use ge_core::combat::{
    Arsenal, Falloff, FireMode, Flight, Gun, GunId, Handling, Pellets, Perks, STAND_IN_PISTOL,
    Shells, Steadiness, WeaponSpec,
};

use crate::{hud::TextSource, mission::resource};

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
            label: 0,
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
        Rack::load(assets)?.arsenal(loadout)
    }
}

const P99: u32 = 0x4b00_0009;
const SILENCED_P99: u32 = 0x4b00_000e;

/// What a campaign level's loadout code puts in the player's hands: a P99,
/// silenced in most levels, or nothing.
pub fn level_start(assets: &mut GameAssets, code: u32) -> Result<Option<Arsenal>> {
    let Some(row_key) = level_gun(code) else {
        return Ok(None);
    };
    let rack = Rack::load(assets)?;
    let (inventory_key, mut spec) = rack.gun(row_key, 0)?;
    // Either form gets the spare rounds of the plain one.
    spec.reserve = rack.gun(P99, 0)?.1.reserve;
    let id = GunId {
        inventory_key,
        attachments: 0,
    };
    Arsenal::new(vec![Gun::full(id, spec)?]).map(Some)
}

fn level_gun(code: u32) -> Option<u32> {
    match code {
        0x4540_0007 => Some(SILENCED_P99),
        0x4540_0014 => Some(P99),
        _ => None,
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
        arsenal(
            loadout,
            |wanted| self.row(wanted),
            |id, loading| self.handling(id, loading),
        )
    }

    /// The inventory key and numbers of the gun with this row key (`4b......`)
    /// or inventory key.
    pub fn gun(&self, key: u32, attachments: u32) -> Result<(u32, WeaponSpec)> {
        let row = if key >> 24 == 0x4b {
            self.row(Row::Key(key))?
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

    fn row(&self, wanted: Row) -> Result<Option<CombatRow>> {
        match wanted {
            Row::Key(key) => weapon_metadata::find_combat_row(&self.guns, key, ROW_LIMIT),
            Row::Variant(gun, variant) => {
                weapon_metadata::find_combat_variant(&self.guns, gun, variant, ROW_LIMIT)
            }
        }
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

/// The identity of a gun, bare, from its row key.
pub fn identity(assets: &mut GameAssets, row_keys: &[u32]) -> Result<Vec<Option<GunId>>> {
    let guns = resource::load(assets, weapon_metadata::RESOURCE, RESOURCE_LIMIT)?;
    row_keys
        .iter()
        .map(|&key| {
            let row = weapon_metadata::find_combat_row(&guns, key, ROW_LIMIT)?;
            Ok(row.map(|row| GunId {
                inventory_key: row.inventory_key,
                attachments: 0,
            }))
        })
        .collect()
}

/// Which row of the guns sheet to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Key(u32),
    /// Another row of the gun with this inventory key.
    Variant(u32, Variant),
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

/// Whether a gun's shots stay off the radar. The two rows are the original's;
/// that a silencer attachment does the same is inferred.
pub(super) fn silenced(gun: GunId) -> bool {
    matches!(gun.inventory_key, 0x4b00_0022 | 0x4b00_0048) || gun.attachments & SILENCER != 0
}

/// One loadout a split-screen player can pick.
pub struct Choice {
    pub key: u32,
    pub name: String,
    pub guns: Arsenal,
}

/// The original menu's loadouts, in its order. One
/// that cannot be read is reported and left out.
pub fn choices(assets: &mut GameAssets) -> Result<Vec<Choice>> {
    let table = resource::load(assets, LOADOUT_RESOURCE, RESOURCE_LIMIT)?;
    let text = assets.load_edb("o_text.edb")?;
    let rack = Rack::load(assets)?;
    let choice = |key| -> Result<Choice> {
        let loadout =
            weapon_metadata::find_loadout(&table, key, ROW_LIMIT)?.context("the row is absent")?;
        let name = text
            .units(loadout.label)?
            .context("the loadout has no name")?;
        Ok(Choice {
            key,
            name: String::from_utf16(&name)?,
            guns: rack.arsenal(loadout)?,
        })
    };
    Ok(weapon_metadata::SPLIT_SCREEN_LOADOUTS
        .filter_map(|key| {
            choice(key)
                .inspect_err(|error| eprintln!("loadout {key:08x} is not offered: {error:#}"))
                .ok()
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
    find: impl Fn(Row) -> Result<Option<CombatRow>>,
    handling: impl Fn(GunId, Loading) -> Handling,
) -> Result<Arsenal> {
    let guns = std::iter::once(loadout.main)
        .chain(loadout.sidearm)
        .map(|gun| {
            let sight = Sight::of(gun.attachment_flags);
            let mut row = find(Row::Key(gun.row_key))?
                .with_context(|| format!("the guns sheet has no row {:#010x}", gun.row_key))?;
            if gun.attachment_flags & SILENCER != 0 {
                match find(Row::Variant(row.inventory_key, Variant::Silenced))? {
                    Some(silenced) => row = silenced,
                    None => eprintln!(
                        "gun {:#010x} has no silenced row and keeps its own numbers",
                        gun.row_key
                    ),
                }
            }
            let id = GunId {
                inventory_key: row.inventory_key,
                attachments: gun.attachment_flags,
            };
            let spec = spec(&row, handling(id, Loading::of(&row)))
                .with_context(|| format!("gun {:#010x} is unusable", gun.row_key))?;
            let launcher = (gun.attachment_flags & LAUNCHER != 0)
                .then(|| {
                    let row = find(Row::Variant(row.inventory_key, Variant::Launcher))?
                        .with_context(|| format!("gun {:#010x} has no launcher", gun.row_key))?;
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

/// The row's multiplayer numbers, and its damage to a mission's enemies.
fn spec(row: &CombatRow, handling: Handling) -> Result<WeaponSpec> {
    let mode = *modes(row)?.first().context("weapon has no firing mode")?;
    numbers(row, mode, handling)
}

fn numbers(row: &CombatRow, mode: FireMode, handling: Handling) -> Result<WeaponSpec> {
    ensure!(row.rounds_per_second > 0., "weapon has no rate of fire");
    let falloff = |damage: Damage| Falloff {
        near: damage.near / FULL_HEALTH,
        near_distance: damage.near_distance,
        far_distance: damage.far_distance,
        far: damage.far / FULL_HEALTH,
    };
    Ok(WeaponSpec {
        damage: falloff(row.multiplayer),
        mission_damage: falloff(row.single_player),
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
