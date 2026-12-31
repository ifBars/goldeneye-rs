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
    pub loaded: f32,
    pub reloaded: f32,
    pub lowered: f32,
    pub raised: f32,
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
    /// `launcher` picks the versions for a gun with a grenade launcher.
    pub fn arm_times(&self, arms: &Edb, gun: u32, launcher: bool) -> Result<ArmTimes> {
        let seconds = |general: u32, event: u32| -> Result<f32> {
            let script = self.action_script(arms, gun, general, launcher, FIRST)?;
            read(arms, script)?
                .event_seconds(event, SCRIPT_COMMANDS)?
                .with_context(|| format!("script {script:#010x} has no event {event:#010x}"))
        };
        Ok(ArmTimes {
            loaded: seconds(RELOAD, LOADED)?,
            reloaded: seconds(RELOAD, DONE)?,
            lowered: seconds(LOWER, LOWERED)?,
            raised: seconds(RAISE, DONE)?,
        })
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
