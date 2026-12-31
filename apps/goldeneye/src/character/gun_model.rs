//! A gun built from the rigid parts its own scripts place and move.
use super::{
    GUNS, bounds,
    guns::{Grip, Shots},
    join, materials,
};
use anyhow::{Context, Result, ensure};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    scene::Geometry,
    weapon_static::parts::{GunPart, GunScript},
};
use ge_core::frontend_animation::{Key, Pose, multiply, sample_quaternion, sample_vector};
use ge_render::MaterialImage;
use std::{collections::BTreeMap, ops::Range};

const SILENCER: u32 = 0x8;
const REFLEX: u32 = 0x10;
const ACOG: u32 = 0x20;
const LASER: u32 = 0x40;
const THERMAL: u32 = 0x80;
const LAUNCHER: u32 = 0x100;
const SIGHTS: u32 = REFLEX | ACOG | THERMAL;

/// Whether a part belongs on a gun with these attachment flags. The rule was
/// read from the original's code.
pub(super) fn fitted(tag: Option<u32>, attachments: u32) -> bool {
    let has = |flags| attachments & flags != 0;
    match tag {
        Some(0x1500_00cd) => has(SILENCER),
        Some(0x1500_00d7) => has(REFLEX),
        Some(0x1500_014f) => has(ACOG),
        Some(0x1500_0150) => has(LASER),
        Some(0x1500_0157) => has(THERMAL),
        Some(0x1500_00da | 0x1500_00dc | 0x1500_00dd | 0x1500_0158) => has(LAUNCHER),
        Some(0x1500_00d9) => !has(LAUNCHER),
        Some(0x1500_0182 | 0x1500_019a) => has(SIGHTS),
        Some(0x1500_0183 | 0x1500_0199 | 0x1500_01cf) => !has(SIGHTS),
        // The gun's own scope.
        Some(0x1500_00de) => !has(THERMAL),
        // Never while the gun is held normally.
        Some(0x1500_0187) => false,
        _ => true,
    }
}

/// The scripts one gun plays. Without one of its own for an action, a gun
/// keeps still.
#[derive(Debug, Clone)]
pub(super) struct GunLook {
    /// The whole gun as a single plain mesh.
    pub mesh: u32,
    pub attachments: u32,
    pub idle: GunScript,
    pub empty: Option<GunScript>,
    pub fire: Option<GunScript>,
    pub reload: Option<GunScript>,
    pub empty_reload: Option<GunScript>,
}

impl GunLook {
    /// A gun of a single mesh, which never moves.
    pub fn plain(mesh: u32) -> Self {
        Self {
            mesh,
            attachments: 0,
            idle: GunScript {
                frames_per_second: 30.,
                frames: 1,
                parts: vec![GunPart {
                    mesh,
                    tag: None,
                    slot: 0,
                    parent: None,
                    start: 0,
                    position: Vec::new(),
                    turn: Vec::new(),
                    scale: Vec::new(),
                }],
            },
            empty: None,
            fire: None,
            reload: None,
            empty_reload: None,
        }
    }

    fn scripts(&self) -> impl Iterator<Item = &GunScript> {
        std::iter::once(&self.idle).chain(
            [&self.empty, &self.fire, &self.reload, &self.empty_reload]
                .into_iter()
                .flatten(),
        )
    }

    /// Whether every part can be placed on every frame.
    pub fn check(&self) -> Result<()> {
        for script in self.scripts() {
            ensure!(
                script.frames <= MAXIMUM_FRAMES,
                "a gun script has {} frames",
                script.frames
            );
            for (_, part) in keyed(script, self.attachments) {
                let usable = finite(&part.position) && finite(&part.turn) && finite(&part.scale);
                ensure!(usable, "a gun part has a key that is not a number");
                for frame in u32::try_from(part.start).unwrap_or(0)..=script.frames {
                    let place = matrix(script, part, frame as f32, 0)?;
                    ensure!(
                        place.iter().all(|value| value.is_finite()),
                        "a gun part has no place on frame {frame}"
                    );
                }
            }
        }
        Ok(())
    }

    /// The script for what the hands do, and the seconds into it.
    fn playing(&self, grip: &Grip, shots: &Shots) -> (&GunScript, f32) {
        let running = |script: &Option<GunScript>, at: f32| {
            script
                .as_ref()
                .filter(|script| at * script.frames_per_second < script.frames as f32)
                .is_some()
        };
        if let Some(at) = grip.reload {
            let empty = self.empty_reload.as_ref().filter(|_| shots.emptied);
            let script = empty.or(self.reload.as_ref()).unwrap_or(&self.idle);
            return (script, at);
        }
        match (&self.fire, shots.since) {
            (Some(fire), Some(at)) if running(&self.fire, at) => (fire, at),
            _ => {
                let empty = self.empty.as_ref().filter(|_| grip.empty);
                (empty.unwrap_or(&self.idle), 0.)
            }
        }
    }
}

/// The nth use of a mesh in a script. Scripts name the same parts by mesh, in
/// any order.
type PieceKey = (u32, usize);

/// Each part with its key, but for those of other attachments.
fn keyed(script: &GunScript, attachments: u32) -> impl Iterator<Item = (PieceKey, &GunPart)> {
    let mut seen = BTreeMap::new();
    script
        .parts
        .iter()
        .map(move |part| {
            let nth = seen.entry(part.mesh).or_insert(0);
            *nth += 1;
            ((part.mesh, *nth), part)
        })
        .filter(move |(_, part)| fitted(part.tag, attachments))
}

/// A gun's parts among a rig's corners.
#[derive(Default)]
pub(super) struct GunModel {
    pub look: Option<GunLook>,
    /// The bone that holds the gun, where it is in the bind pose.
    pub joint: [f32; 3],
    pub pieces: Vec<(PieceKey, Range<usize>)>,
}

impl GunModel {
    /// The model of the gun's parts, or of its single plain mesh if a part
    /// cannot be read or placed.
    pub fn load(
        assets: &mut GameAssets,
        guns: &Edb,
        look: GunLook,
        joint: [f32; 3],
    ) -> Result<(Self, Geometry, BTreeMap<usize, MaterialImage>)> {
        let plain = look.mesh;
        look.check()
            .and_then(|()| Self::load_parts(assets, guns, look, joint))
            .or_else(|error| {
                eprintln!("gun {plain:#010x} is drawn as one plain mesh: {error:#}");
                Self::load_parts(assets, guns, GunLook::plain(plain), joint)
            })
    }

    /// All parts any script needs as one mesh. Their corners stay in each
    /// part's own space.
    fn load_parts(
        assets: &mut GameAssets,
        guns: &Edb,
        look: GunLook,
        joint: [f32; 3],
    ) -> Result<(Self, Geometry, BTreeMap<usize, MaterialImage>)> {
        let mut geometry: Option<Geometry> = None;
        let mut pieces: Vec<(PieceKey, Range<usize>)> = Vec::new();
        for script in look.scripts() {
            for (key, part) in keyed(script, look.attachments) {
                if pieces.iter().any(|(known, _)| *known == key) {
                    continue;
                }
                let entity = guns
                    .entity_reference_index(part.mesh)?
                    .with_context(|| format!("gun part {:#010x} is absent", part.mesh))?;
                let mesh = guns.entity_geometry_at(entity)?;
                ensure!(
                    geometry
                        .as_ref()
                        .is_none_or(|all| all.texture_bindings == mesh.texture_bindings),
                    "gun parts have different texture tables"
                );
                let start = geometry.as_ref().map_or(0, |all| all.vertices.len());
                pieces.push((key, start..start + mesh.vertices.len()));
                join(&mut geometry, mesh)?;
            }
        }
        let mut geometry = geometry
            .with_context(|| format!("a gun of {GUNS:#010x} has no parts for its attachments"))?;
        geometry.bounds = bounds(&geometry);
        let materials = materials(assets, guns, &geometry)?;
        let model = Self {
            look: Some(look),
            joint,
            pieces,
        };
        Ok((model, geometry, materials))
    }

    /// Where each piece is now, or nothing for one that is not shown.
    pub fn places(&self, grip: &Grip, shots: &Shots) -> Result<Vec<Option<[f32; 16]>>> {
        let Some(look) = &self.look else {
            return Ok(vec![None; self.pieces.len()]);
        };
        let (script, seconds) = look.playing(grip, shots);
        let frame = seconds * script.frames_per_second;
        let started = |part: &GunPart| f32::from(part.start) <= frame;
        let mut found = BTreeMap::new();
        for (key, part) in keyed(script, look.attachments) {
            // A later part takes over the slot; of two at once, the last does.
            let mut after = false;
            let replaced = script.parts.iter().any(|other| {
                let later = other.start > part.start || (after && other.start == part.start);
                after |= std::ptr::eq(other, part);
                other.slot == part.slot
                    && later
                    && started(other)
                    && fitted(other.tag, look.attachments)
            });
            if started(part) && !replaced {
                found.insert(key, matrix(script, part, frame, 0)?);
            }
        }
        Ok(self
            .pieces
            .iter()
            .map(|(key, _)| found.get(key).copied())
            .collect())
    }
}

/// Far more than any gun's script runs for.
const MAXIMUM_FRAMES: u32 = 1024;
const MAXIMUM_DEPTH: usize = 16;

fn matrix(script: &GunScript, part: &GunPart, frame: f32, depth: usize) -> Result<[f32; 16]> {
    ensure!(depth < MAXIMUM_DEPTH, "gun parts hang from each other");
    let mut pose = Pose::default();
    // Keys count from when the part appears.
    let at = frame - f32::from(part.start);
    if !part.position.is_empty() {
        pose.translation = sample_vector(&keys(&part.position), at, &mut 0)?.0;
    }
    if !part.turn.is_empty() {
        pose.rotation = sample_quaternion(&keys(&part.turn), at, &mut 0)?.0;
    }
    if !part.scale.is_empty() {
        let scale = sample_vector(&keys(&part.scale), at, &mut 0)?.0;
        pose.scale[..3].copy_from_slice(&scale);
    }
    let own = pose.matrix()?;
    let parent = part.parent.and_then(|slot| {
        script
            .parts
            .iter()
            .filter(|other| other.slot == slot && f32::from(other.start) <= frame)
            .max_by_key(|other| other.start)
    });
    match parent {
        Some(parent) => multiply(&matrix(script, parent, frame, depth + 1)?, &own),
        None => Ok(own),
    }
}

fn finite<const N: usize>(keys: &[ge_assets::frontend_script::Key<N>]) -> bool {
    keys.iter()
        .all(|key| key.time.is_finite() && key.value.iter().all(|value| value.is_finite()))
}

fn keys<const N: usize>(keys: &[ge_assets::frontend_script::Key<N>]) -> Vec<Key<N>> {
    keys.iter()
        .map(|key| Key {
            frame: key.time,
            value: key.value,
        })
        .collect()
}
