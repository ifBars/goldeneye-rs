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
const RAISE: u32 = 0x0900_0769;
const LOWER: u32 = 0x0900_076d;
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
    pub loaded: f32,
    pub reloaded: f32,
    pub lowered: f32,
    pub raised: f32,
}

impl WeaponTables {
    /// `gun` is an inventory key and `arms` the whole [`ARMS_RESOURCE`].
    /// `launcher` picks the versions for a gun with a grenade launcher.
    pub fn arm_times(&self, arms: &Edb, gun: u32, launcher: bool) -> Result<ArmTimes> {
        let modes = arms.animation_modes()?;
        let seconds = |general: u32, event: u32| -> Result<f32> {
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
        };
        Ok(ArmTimes {
            loaded: seconds(RELOAD, LOADED)?,
            reloaded: seconds(RELOAD, DONE)?,
            lowered: seconds(LOWER, LOWERED)?,
            raised: seconds(RAISE, DONE)?,
        })
    }
}
