//! Which animations a gun plays, and how long its arm animations take.
//!
//! The weapon tables swap each general mode for the gun's own. The script comes
//! from the transition out of the baseline mode; the original starts from
//! whatever mode is playing.
use super::{MappingKind, QueryBudget, WeaponTables};
use crate::{
    animation_modes::ExtractionBudget,
    edb::Edb,
    frontend_script::{Command, Script},
};
use anyhow::{Context, Result, ensure};

/// `cp_bondfp.edb`: the first-person arms' modes and their scripts.
pub const ARMS_RESOURCE: u32 = 0x0102_0016;

/// General modes, which every gun swaps for its own.
pub const IDLE: u32 = 0x0900_0765;
pub const AIMED_IDLE: u32 = 0x0900_07a7;
pub const FIRE: u32 = 0x0900_05d7;
pub const AIMED_FIRE: u32 = 0x0900_07ab;
pub const RELOAD: u32 = 0x0900_05db;
pub const RAISE: u32 = 0x0900_0769;
pub const LOWER: u32 = 0x0900_076d;
/// The grenade launcher under a rifle.
const LAUNCHER_RELOAD: u32 = 0x0900_0c3d;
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
const MAXIMUM_CLIPS: usize = 64;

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

/// One clip an action plays, whole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActionClip {
    /// Coded reference in the same file as the action's script.
    pub animation: u32,
    /// The clip's place in a mix of several, from 0 to 1. For first-person
    /// idling it seems to be the player's speed.
    pub key: f32,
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
        let script = self.action_script(arms, gun, general, launcher, FIRST)?;
        read(arms, script)?
            .event_seconds(event, SCRIPT_COMMANDS)?
            .with_context(|| format!("script {script:#010x} has no event {event:#010x}"))
    }

    /// The clips `gun` plays for a general mode, in the order of their keys.
    /// `animations` is the whole file that belongs to `kind`.
    pub fn action_clips(
        &self,
        animations: &Edb,
        gun: u32,
        general: u32,
        launcher: bool,
        kind: MappingKind,
    ) -> Result<Vec<ActionClip>> {
        let script = self.action_script(animations, gun, general, launcher, kind)?;
        clips(&read(animations, script)?.commands(SCRIPT_COMMANDS)?)
            .with_context(|| format!("script {script:#010x}"))
    }

    fn action_script(
        &self,
        animations: &Edb,
        gun: u32,
        general: u32,
        launcher: bool,
        kind: MappingKind,
    ) -> Result<u32> {
        let modes = animations.animation_modes()?;
        let mode = self.map_action(gun, general, u32::from(launcher), kind, QUERY, |mode| {
            Ok(modes.resolve_mode(mode)?.is_some())
        })?;
        ensure!(mode.mapped, "no mode of its own for {general:#010x}");
        Ok(modes
            .first_preload_class_four(mode.output, EXTRACTION)?
            .with_context(|| format!("mode {:#010x} starts no script", mode.output))?
            .reference)
    }
}

const FIRST: MappingKind = MappingKind::FirstPerson;

fn read(animations: &Edb, script: u32) -> Result<Script<'_>> {
    animations
        .frontend_script(script)?
        .with_context(|| format!("script {script:#010x} is absent"))
}

/// The first record that plays an animation.
fn clips(commands: &[Command]) -> Result<Vec<ActionClip>> {
    for command in commands {
        let Some(play) = command.play_animation(MAXIMUM_CLIPS)? else {
            continue;
        };
        let mut clips = play
            .normal_clips
            .iter()
            .map(|clip| {
                ensure!(
                    clip.file_reference_raw == u32::MAX,
                    "an animation is in another file"
                );
                let key = f32::from_bits(clip.blend_key_bits);
                ensure!(key.is_finite(), "an animation has no usable key");
                Ok(ActionClip {
                    animation: clip.animation_reference,
                    key,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(!clips.is_empty(), "an animation record has no clips");
        clips.sort_by(|a, b| a.key.total_cmp(&b.key));
        return Ok(clips);
    }
    anyhow::bail!("the script plays no animation")
}

#[cfg(test)]
#[path = "tests/arms.rs"]
mod tests;
