//! A stand-in weapon's numbers, read from the disc's guns sheet.
use anyhow::{Context, Result, bail, ensure};
use ge_assets::{
    resource::GameAssets,
    weapon_metadata::{self, CombatRow, Mode},
};
use ge_core::combat::{Falloff, FireMode, WeaponSpec};

const ROW_LIMIT: usize = 4096;
/// Health in the sheet's damage unit; `ge_core::combat` counts in fractions.
const FULL_HEALTH: f32 = 100.;
/// Authored. The original's reload lasts as long as each gun's arm animation,
/// which is not read yet.
const RELOAD_SECONDS: f32 = 2.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Gun {
    P99,
    Sigmus9,
    Ak47,
    Wolfe44,
}

impl Gun {
    const fn inventory_key(self) -> u32 {
        match self {
            Self::P99 => 0x0200_016e,
            Self::Sigmus9 => 0x0200_031e,
            Self::Ak47 => 0x0200_0319,
            Self::Wolfe44 => 0x0200_074e,
        }
    }

    pub fn load(self, assets: &mut GameAssets) -> Result<WeaponSpec> {
        let guns =
            crate::mission::resource::load(assets, weapon_metadata::RESOURCE, 16 * 1024 * 1024)?;
        let row = weapon_metadata::find_combat(&guns, self.inventory_key(), ROW_LIMIT)?
            .with_context(|| format!("the guns sheet has no row for {self:?}"))?;
        spec(&row).with_context(|| format!("{self:?} cannot be used"))
    }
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
        reload_time: RELOAD_SECONDS,
        range: row.projectile_speed * row.projectile_life,
        mode,
    })
}

#[cfg(test)]
#[path = "tests/original_gun.rs"]
mod tests;
