//! How long a gun's arm animations take.
//!
//! The weapon tables swap each general mode for the gun's own. The script comes
//! from the transition out of the baseline mode; the original starts from
//! whatever mode is playing.
use super::{MappingKind, QueryBudget, WeaponTables};
use crate::{animation_modes::ExtractionBudget, edb::Edb};
use anyhow::{Context, Result, ensure};

/// `cp_bondfp.edb`: the first-person arms' modes and their scripts.
pub const ARMS_RESOURCE: u32 = 0x0102_0016;

const RELOAD: u32 = 0x0900_05db;
/// The grenade launcher under a rifle.
const LAUNCHER_RELOAD: u32 = 0x0900_0c3d;
const RAISE: u32 = 0x0900_0769;
const LOWER: u32 = 0x0900_076d;
/// Loading one round, for guns that do so, and putting the arms back.
const SHELL: u32 = 0x0900_0a17;
const SHELL_FINISH: u32 = 0x0900_0a18;
/// The start of such a reload moves on to the first round.
const SHELL_STARTED: u32 = 0x1600_002a;
/// The next round, or the finish.
const SHELL_NEXT: u32 = 0x1600_0193;
/// The rounds move into the magazine.
const LOADED: u32 = 0x1600_0185;
/// The gun is out of the player's hands.
const LOWERED: u32 = 0x1600_0186;
/// The arms are free again.
const DONE: u32 = 0x1600_018e;

const QUERY: QueryBudget = QueryBudget {
    map_rows: 4096,
    remap_steps: 64,
};
const EXTRACTION: ExtractionBudget = ExtractionBudget {
    transitions: 4096,
    commands: 16384,
    groups: 4096,
    children: 16384,
};
const SCRIPT_COMMANDS: usize = 4096;

/// Seconds from the start of each animation to the event that matters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmTimes {
    pub reload: ReloadTimes,
    pub lowered: f32,
    pub raised: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReloadTimes {
    /// The whole magazine at once: until it is in, and until the arms are free.
    Magazine {
        loaded: f32,
        finished: f32,
    },
    Shells(ShellTimes),
}

/// Seconds of the parts of a reload that loads one round at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellTimes {
    pub started: f32,
    pub loaded: f32,
    pub next: f32,
    pub finished: f32,
}

impl WeaponTables {
    /// `gun` is an inventory key and `arms` the whole [`ARMS_RESOURCE`].
    /// `launcher` picks the versions for a gun with a grenade launcher, and
    /// `shells` is for a gun whose row says it loads one round at a time.
    pub fn arm_times(
        &self,
        arms: &Edb,
        gun: u32,
        launcher: bool,
        shells: bool,
    ) -> Result<ArmTimes> {
        let seconds = |general, event| self.arm_seconds(arms, gun, launcher, general, event);
        let reload = if shells {
            ReloadTimes::Shells(ShellTimes {
                started: seconds(RELOAD, SHELL_STARTED)?,
                loaded: seconds(SHELL, LOADED)?,
                next: seconds(SHELL, SHELL_NEXT)?,
                finished: seconds(SHELL_FINISH, DONE)?,
            })
        } else {
            ReloadTimes::Magazine {
                loaded: seconds(RELOAD, LOADED)?,
                finished: seconds(RELOAD, DONE)?,
            }
        };
        Ok(ArmTimes {
            reload,
            lowered: seconds(LOWER, LOWERED)?,
            raised: seconds(RAISE, DONE)?,
        })
    }

    /// Seconds until a grenade is in the launcher under `gun`, and until the
    /// arms are free.
    pub fn launcher_reload(&self, arms: &Edb, gun: u32) -> Result<ReloadTimes> {
        let seconds = |event| self.arm_seconds(arms, gun, true, LAUNCHER_RELOAD, event);
        Ok(ReloadTimes::Magazine {
            loaded: seconds(LOADED)?,
            finished: seconds(DONE)?,
        })
    }

    /// The seconds until `event` in the gun's version of a general mode.
    fn arm_seconds(
        &self,
        arms: &Edb,
        gun: u32,
        launcher: bool,
        general: u32,
        event: u32,
    ) -> Result<f32> {
        let modes = arms.animation_modes()?;
        let mode = self.map_action(
            gun,
            general,
            u32::from(launcher),
            MappingKind::FirstPerson,
            QUERY,
            |mode| Ok(modes.resolve_mode(mode)?.is_some()),
        )?;
        ensure!(mode.mapped, "no mode of its own for {general:#010x}");
        let script = modes
            .first_preload_class_four(mode.output, EXTRACTION)?
            .with_context(|| format!("mode {:#010x} starts no script", mode.output))?;
        arms.frontend_script(script.reference)?
            .with_context(|| format!("script {:#010x} is absent", script.reference))?
            .event_seconds(event, SCRIPT_COMMANDS)?
            .with_context(|| {
                format!(
                    "script {:#010x} has no event {event:#010x}",
                    script.reference
                )
            })
    }
}
