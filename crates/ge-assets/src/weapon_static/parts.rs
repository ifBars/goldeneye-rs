//! Guns as the game builds them: a script of rigid parts for each thing the
//! gun does. All of them live in the guns resource.
use super::{MapRef, WeaponRecord, WeaponTables};
use crate::{
    edb::Edb,
    frontend_script::{InstanceKind, Key, LinearKeys, ROTATION, SCALE, Script, TRANSLATION},
};
use anyhow::{Context, Result, ensure};

/// General modes, which the tables swap for each gun model's own script. The
/// numbers are the scripts of the first pistol.
pub const PARTS_IDLE: u32 = 0x0400_1dac;
pub const PARTS_FIRE: u32 = 0x0400_207d;
pub const PARTS_RELOAD: u32 = 0x0400_1dad;
/// The magazine is empty, on guns whose slide then stays back.
pub const PARTS_EMPTY: u32 = 0x0400_286e;
pub const PARTS_EMPTY_RELOAD: u32 = 0x0400_2872;

const MAP_ROWS: usize = 256;
const COMMANDS: usize = 1024;
const KEYS: usize = 1024;

/// One mesh of a gun, and how it moves in the gun's own space.
#[derive(Debug, Clone, PartialEq)]
pub struct GunPart {
    /// Entity in the guns resource.
    pub mesh: u32,
    /// Says which attachments the part belongs to.
    pub tag: Option<u32>,
    pub slot: u8,
    pub parent: Option<u8>,
    /// The frame that puts the part in its slot.
    pub start: i16,
    /// Without keys a part stays unmoved, unturned or unscaled.
    pub position: Vec<Key<3>>,
    pub turn: Vec<Key<4>>,
    pub scale: Vec<Key<3>>,
}

/// The complete gun while it does one thing.
#[derive(Debug, Clone, PartialEq)]
pub struct GunScript {
    pub frames_per_second: f32,
    pub frames: u32,
    pub parts: Vec<GunPart>,
}

impl WeaponRecord<'_> {
    fn parts_map(&self) -> Result<Option<MapRef>> {
        self.map_field(0x1c)
    }
}

impl WeaponTables {
    /// The script that `gun`, an inventory key, plays for a general mode, if it
    /// has one. A `launcher` without a script of its own gets the plain one.
    pub fn parts_script(&self, gun: u32, general: u32, launcher: bool) -> Result<Option<u32>> {
        let Some(record) = self.record(gun) else {
            return Ok(None);
        };
        let map = record.parts_map()?;
        for variant in [u32::from(launcher), 0] {
            let script = self.map_lookup(map, general, variant, MAP_ROWS)?.mapped_raw;
            if script != 0 {
                return Ok(Some(script));
            }
        }
        Ok(None)
    }
}

/// Read a script's parts from the guns resource. Records that are not parts,
/// such as effects, are left out.
pub fn gun_script(guns: &Edb, reference: u32) -> Result<GunScript> {
    let script = guns
        .frontend_script(reference)?
        .with_context(|| format!("gun script {reference:#010x} is absent"))?;
    read(script).with_context(|| format!("gun script {reference:#010x}"))
}

fn read(script: Script<'_>) -> Result<GunScript> {
    let header = script.header()?;
    ensure!(
        header.frames_per_second.is_finite() && header.frames_per_second > 0.,
        "the script has no frame rate"
    );
    let mut parts = Vec::new();
    for command in script.commands(COMMANDS)? {
        let Some(instance) = command
            .instance()?
            .filter(|instance| instance.kind == InstanceKind::Entity)
        else {
            continue;
        };
        ensure!(
            instance.file_reference_raw == u32::MAX,
            "a part is in another file"
        );
        let track = script.track_bundle(instance.track_selector)?;
        let vector = |channel| -> Result<Vec<Key<3>>> {
            match track.linear_keys(channel, KEYS)? {
                Some(LinearKeys::Vector(keys)) => Ok(keys),
                _ => Ok(Vec::new()),
            }
        };
        parts.push(GunPart {
            mesh: instance.reference_raw,
            tag: (instance.word_0c_raw != u32::MAX).then_some(instance.word_0c_raw),
            slot: instance.slot,
            parent: (instance.parent_slot_raw != u8::MAX).then_some(instance.parent_slot_raw),
            start: command.start,
            position: vector(TRANSLATION)?,
            turn: match track.linear_keys(ROTATION, KEYS)? {
                Some(LinearKeys::Quaternion(keys)) => keys,
                _ => Vec::new(),
            },
            scale: vector(SCALE)?,
        });
    }
    ensure!(!parts.is_empty(), "the script has no parts");
    Ok(GunScript {
        frames_per_second: header.frames_per_second,
        frames: header.duration_raw,
        parts,
    })
}

#[cfg(test)]
#[path = "tests/parts.rs"]
mod tests;
