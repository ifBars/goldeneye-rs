//! Combat effects: scripts that start meshes, particles and lights on set
//! frames, the particle records they name, and the marked points on a model
//! that effects start from. See "Effects" in docs/asset-formats.md.
use crate::{
    binary::Bytes,
    edb::Table,
    frontend_script::{ALPHA, Command, Key, LinearKeys, RGB, ROTATION, SCALE, Script, TRANSLATION},
};
use anyhow::{Context, Result, bail, ensure};

const COMMANDS: usize = 1024;
const KEYS: usize = 1024;
const MESH: u8 = 3;
const PARTICLES: u8 = 6;
const LIGHT: u8 = 7;

/// What an item shows. References are to the script's own file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EffectKind {
    Mesh(u32),
    Particles(u32),
    Light {
        rgba: [u8; 4],
        /// Full and no strength, inferred.
        radii: [f32; 2],
    },
}

/// Key times count in frames from the item's start. Without keys an item stays
/// unmoved, unturned, unscaled or uncolored.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectItem {
    pub kind: EffectKind,
    pub start: i16,
    pub duration: i16,
    pub position: Vec<Key<3>>,
    pub turn: Vec<Key<4>>,
    pub scale: Vec<Key<3>>,
    pub color: Vec<Key<3>>,
    pub alpha: Vec<Key<1>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectScript {
    pub frames_per_second: f32,
    pub frames: u32,
    pub items: Vec<EffectItem>,
}

/// Read an effect. Sounds, nested scripts and anything else are left out.
pub(crate) fn read(script: Script<'_>) -> Result<EffectScript> {
    let header = script.header()?;
    ensure!(
        header.frames_per_second.is_finite() && header.frames_per_second > 0.,
        "the effect has no frame rate"
    );
    let mut items = Vec::new();
    for command in script.commands(COMMANDS)? {
        if let Some(kind) = kind(&command)? {
            items.push(item(script, &command, kind)?);
        }
    }
    Ok(EffectScript {
        frames_per_second: header.frames_per_second,
        frames: header.duration_raw,
        items,
    })
}

fn kind(command: &Command) -> Result<Option<EffectKind>> {
    let b = Bytes(&command.bytes_raw);
    let own = |make: fn(u32) -> EffectKind| -> Result<Option<EffectKind>> {
        ensure!(
            b.u32(0x10)? == u32::MAX,
            "an effect's part is in another file"
        );
        Ok(Some(make(b.u32(0x14)?)))
    };
    match command.opcode {
        MESH => own(EffectKind::Mesh),
        PARTICLES => own(EffectKind::Particles),
        LIGHT => Ok(Some(EffectKind::Light {
            rgba: b.u32(0x18)?.to_be_bytes(),
            radii: [b.f32(0x1c)?, b.f32(0x20)?],
        })),
        _ => Ok(None),
    }
}

fn item(script: Script<'_>, command: &Command, kind: EffectKind) -> Result<EffectItem> {
    let b = Bytes(&command.bytes_raw);
    ensure!(
        b.range(11, 1)?[0] == u8::MAX,
        "an effect's part hangs from another"
    );
    let track = script.track_bundle(b.u16(8)?)?;
    let vector = |channel| -> Result<Vec<Key<3>>> {
        Ok(match track.linear_keys(channel, KEYS)? {
            Some(LinearKeys::Vector(keys)) => keys,
            _ => Vec::new(),
        })
    };
    Ok(EffectItem {
        kind,
        start: command.start,
        duration: command.duration,
        position: vector(TRANSLATION)?,
        turn: match track.linear_keys(ROTATION, KEYS)? {
            Some(LinearKeys::Quaternion(keys)) => keys,
            _ => Vec::new(),
        },
        scale: vector(SCALE)?,
        color: vector(RGB)?,
        alpha: match track.linear_keys(ALPHA, KEYS)? {
            Some(LinearKeys::Scalar(keys)) => keys,
            _ => Vec::new(),
        },
    })
}

/// What one kind of particle looks like.
#[derive(Debug, Clone, PartialEq)]
pub enum ParticleShape {
    /// One of these textures, by index in the texture directory.
    Sprite { textures: Vec<usize> },
    /// One of these mesh references.
    Mesh { meshes: Vec<u32> },
}

/// A value at a percentage of a particle's life, and its change per percent
/// from there on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleKey {
    pub channel: u32,
    pub percent: f32,
    pub value: f32,
    pub slope: f32,
}

/// Field names follow docs/asset-formats.md. A pair is a value and its random
/// spread to either side.
#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    pub shape: ParticleShape,
    pub flags: u32,
    pub delay_seconds: f32,
    pub seconds_per_tick: f32,
    pub producing_seconds: [f32; 2],
    pub sort_bias: f32,
    /// 8 x, 0x10 y, 0x20 z take a random first angle; 1 points Z along the way.
    pub turn_flags: u16,
    pub start: [[f32; 3]; 2],
    pub size: [[f32; 3]; 2],
    pub velocity_add: [f32; 3],
    pub velocity_multiply: [f32; 3],
    pub angle_a: [f32; 2],
    pub angle_b: [f32; 2],
    pub speed: [f32; 2],
    pub life_seconds: [f32; 2],
    pub per_tick: f32,
    pub most: u32,
    pub stays_in_world: bool,
    pub keys: Vec<ParticleKey>,
}

const SPRITE: u32 = 1;
const PARTICLE_MESH: u32 = 3;
const MAXIMUM_SHAPES: u32 = 64;

pub(crate) fn particle(data: &[u8], table: &Table, reference: u32) -> Result<Option<Particle>> {
    let Some(index) = crate::reference::resolve(data, table, 16, reference)? else {
        return Ok(None);
    };
    let b = Bytes(data);
    let at = b.u32(table.offset + index * 16 + 8)? as usize;
    b.range(at, 0x110).context("short particle record")?;
    let float = |offset: usize| -> Result<f32> {
        let value = b.f32(at + offset)?;
        ensure!(value.is_finite(), "particle field {offset:#x} is no number");
        Ok(value)
    };
    let pair = |offset| Ok::<_, anyhow::Error>([float(offset)?, float(offset + 4)?]);
    let vector = |offset| -> Result<[f32; 3]> {
        Ok([float(offset)?, float(offset + 4)?, float(offset + 8)?])
    };
    // A count, then an offset from its own place.
    let list = |offset: usize| -> Result<Vec<u32>> {
        let count = b.u32(at + offset)?;
        ensure!(count <= MAXIMUM_SHAPES, "particle has {count} shapes");
        if count == 0 {
            return Ok(Vec::new());
        }
        let start = b.relative(at + offset + 4)?;
        (0..count as usize).map(|i| b.u32(start + i * 4)).collect()
    };
    let shape = match b.u32(at + 4)? {
        SPRITE => ParticleShape::Sprite {
            textures: list(0x100)?.into_iter().map(|i| i as usize).collect(),
        },
        PARTICLE_MESH => ParticleShape::Mesh {
            meshes: list(0x108)?,
        },
        kind => bail!("unsupported particle kind {kind}"),
    };
    let mut keys = Vec::new();
    loop {
        let key = at + 0x110 + keys.len() * 16;
        let channel = b.u32(key)?;
        if channel == u32::MAX {
            break;
        }
        ensure!(keys.len() < KEYS, "particle key budget exhausted");
        keys.push(ParticleKey {
            channel,
            percent: b.f32(key + 4)?,
            value: b.f32(key + 8)?,
            slope: b.f32(key + 12)?,
        });
    }
    ensure!(
        keys.iter().all(|key| [key.percent, key.value, key.slope]
            .iter()
            .all(|v| v.is_finite())),
        "particle key is no number"
    );
    Ok(Some(Particle {
        shape,
        flags: b.u32(at + 0x30)?,
        delay_seconds: float(0x34)?,
        seconds_per_tick: float(0x3c)?,
        producing_seconds: pair(0x40)?,
        sort_bias: float(0x48)?,
        turn_flags: b.u16(at + 0x4e)?,
        start: [vector(0x50)?, vector(0x5c)?],
        size: [vector(0x68)?, vector(0x74)?],
        velocity_add: vector(0x80)?,
        velocity_multiply: vector(0x8c)?,
        angle_a: pair(0xa4)?,
        angle_b: pair(0xac)?,
        speed: pair(0xb4)?,
        life_seconds: pair(0xbc)?,
        per_tick: float(0xc8)?,
        most: b.u32(at + 0xcc)?,
        stays_in_world: b.u32(at + 0xf0)? != 0,
        keys,
    }))
}

/// A marked point of a mesh, in the mesh's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Locator {
    pub tag: u32,
    pub position: [f32; 3],
}

/// The component of an entity that lists its locators.
pub(crate) const LOCATORS: u8 = 5;
const LOCATOR_BYTES: usize = 0x30;
const MAXIMUM_LOCATORS: usize = 256;

pub(crate) fn locators(data: &[u8], at: usize) -> Result<Vec<Locator>> {
    let b = Bytes(data);
    let count = usize::from(b.u16(at)?);
    ensure!(count <= MAXIMUM_LOCATORS, "entity has {count} locators");
    (0..count)
        .map(|index| {
            let row = at + 0x0c + index * LOCATOR_BYTES;
            Ok(Locator {
                tag: b.u32(row)?,
                position: [b.f32(row + 0x14)?, b.f32(row + 0x18)?, b.f32(row + 0x1c)?],
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
