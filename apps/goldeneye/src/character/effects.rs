//! The effects a match shows, read from the disc once.
use super::{GUNS, gun_model::SILENCER, guns::GunFiles};
use crate::mission::resource;
use anyhow::{Context, Result};
use ge_assets::{
    edb::Edb,
    effect::{self, EffectKind, EffectScript, ParticleShape},
    resource::GameAssets,
    scene::Vertex,
    weapon_metadata::{self, MuzzleFlash},
};
use ge_core::{
    combat::GunId,
    effects::{CHANNELS, Key, ParticleSpec},
};
use ge_render::{MaterialImage, Motion, effects::Blend};
use std::{collections::BTreeMap, sync::Arc};

const ROWS: usize = 4096;
const FILE_LIMIT: u32 = 64 * 1024 * 1024;
const EXTERNAL_STEPS: usize = 16;

/// The images of one texture, and how fast they follow each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Flipbook {
    pub first: usize,
    pub count: usize,
    pub per_second: f32,
}

impl Flipbook {
    pub fn at(&self, seconds: f32) -> usize {
        self.first + (seconds * self.per_second).max(0.) as usize % self.count
    }
}

/// How a mesh turns towards the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Facing {
    Fixed,
    Viewer,
    /// Only about its own Z axis, inferred.
    AboutLength,
}

pub(super) struct MeshBatch {
    pub book: Flipbook,
    pub blend: Blend,
    pub facing: Facing,
    /// Three for each triangle.
    pub corners: Vec<Vertex>,
}

pub(super) enum Look {
    Sprite(Flipbook),
    Mesh(Arc<Vec<MeshBatch>>),
}

pub(super) struct ParticleLook {
    pub spec: Arc<ParticleSpec>,
    pub blend: Blend,
    pub sort_bias: f32,
    pub looks: Vec<Look>,
    /// A mesh points its Z axis along its way.
    pub along: bool,
}

pub(super) enum Shown {
    Mesh(Arc<Vec<MeshBatch>>),
    Particles(Arc<ParticleLook>),
}

/// An effect with everything it shows. Lights are left out: no map surface the
/// game draws takes them.
pub(super) struct Effect {
    pub script: EffectScript,
    /// One for each item of the script; a light has none.
    pub shown: Vec<Option<Shown>>,
}

/// One gun's effects, by reference: alone and in split screen, from the hip
/// and aimed.
struct Flash {
    gun: GunId,
    scripts: MuzzleFlash,
}

pub struct EffectLibrary {
    pub(super) images: Vec<MaterialImage>,
    effects: BTreeMap<u32, Arc<Effect>>,
    flashes: Vec<Flash>,
}

impl EffectLibrary {
    /// Everything `guns` start when they shoot. A gun whose effects cannot be
    /// read shoots without them.
    pub fn load(assets: &mut GameAssets, files: &GunFiles, guns: &[GunId]) -> Result<Self> {
        let mut reader = Reader {
            assets,
            files: BTreeMap::new(),
            books: BTreeMap::new(),
            images: Vec::new(),
            meshes: BTreeMap::new(),
            particles: BTreeMap::new(),
        };
        let mut effects = BTreeMap::new();
        let mut flashes = Vec::new();
        for &gun in guns {
            let mut read = || -> Result<Flash> {
                let scripts = if gun.attachments & SILENCER != 0 {
                    weapon_metadata::find_silenced_flash(&files.guns, ROWS)?
                } else {
                    weapon_metadata::find_muzzle_flash(&files.guns, gun.inventory_key, ROWS)?
                }
                .context("the gun has no effects")?;
                for reference in scripts
                    .alone
                    .iter()
                    .chain(&scripts.split)
                    .flatten()
                    .flatten()
                {
                    if !effects.contains_key(reference) {
                        let effect = reader.effect(&files.guns, *reference)?;
                        effects.insert(*reference, Arc::new(effect));
                    }
                }
                Ok(Flash { gun, scripts })
            };
            match read() {
                Ok(flash) => flashes.push(flash),
                Err(error) => eprintln!(
                    "gun {:#010x} shoots without a flash: {error:#}",
                    gun.inventory_key
                ),
            }
        }
        Ok(Self {
            images: reader.images,
            effects,
            flashes,
        })
    }

    /// One of the effects a shot can start; `pick` chooses.
    pub(super) fn flash(
        &self,
        gun: GunId,
        split: bool,
        aimed: bool,
        pick: usize,
    ) -> Option<Arc<Effect>> {
        let scripts = self.flashes.iter().find(|flash| flash.gun == gun)?.scripts;
        let ways = if split { scripts.split } else { scripts.alone };
        let some: Vec<u32> = ways[usize::from(aimed)].into_iter().flatten().collect();
        let reference = some.get(pick.checked_rem(some.len())?)?;
        self.effects.get(reference).cloned()
    }
}

/// Loads each texture, mesh and particle once.
struct Reader<'a> {
    assets: &'a mut GameAssets,
    /// Files that textures refer to.
    files: BTreeMap<u32, Edb>,
    /// By file and hash.
    books: BTreeMap<(u32, u32), Flipbook>,
    images: Vec<MaterialImage>,
    meshes: BTreeMap<(u32, u32), Arc<Vec<MeshBatch>>>,
    particles: BTreeMap<(u32, u32), Arc<ParticleLook>>,
}

impl Reader<'_> {
    fn effect(&mut self, edb: &Edb, reference: u32) -> Result<Effect> {
        let script = edb.effect_script(reference)?;
        let shown = script
            .items
            .iter()
            .map(|item| {
                Ok(match item.kind {
                    EffectKind::Mesh(mesh) => Some(Shown::Mesh(self.mesh(edb, mesh)?)),
                    EffectKind::Particles(particle) => {
                        Some(Shown::Particles(self.particle(edb, particle)?))
                    }
                    EffectKind::Light { .. } => None,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Effect { script, shown })
    }

    /// A texture's images, which can be in another file.
    fn book(&mut self, edb: &Edb, hash: u32) -> Result<Flipbook> {
        let (mut file, mut hash) = (edb.header.hash, hash);
        for _ in 0..EXTERNAL_STEPS {
            if let Some(book) = self.books.get(&(file, hash)) {
                return Ok(*book);
            }
            let owner = if file == edb.header.hash {
                edb
            } else {
                if !self.files.contains_key(&file) {
                    let loaded = resource::load(self.assets, file, FILE_LIMIT)?;
                    self.files.insert(file, loaded);
                }
                &self.files[&file]
            };
            let info = owner.texture_info(hash)?;
            if let Some(other) = info.external_file {
                hash = *info
                    .frames
                    .first()
                    .context("external texture has no target")?;
                file = other;
                continue;
            }
            let mut image = MaterialImage::read(owner, hash)?;
            let Motion {
                later_frames,
                frames_per_second,
                ..
            } = std::mem::take(&mut image.motion);
            let (wrap_s, wrap_t) = (image.wrap_s, image.wrap_t);
            let book = Flipbook {
                first: self.images.len(),
                count: later_frames.len() + 1,
                per_second: frames_per_second,
            };
            self.images.push(image);
            self.images
                .extend(later_frames.into_iter().map(|image| MaterialImage {
                    image,
                    wrap_s,
                    wrap_t,
                    motion: Motion::default(),
                }));
            self.books.insert((file, hash), book);
            return Ok(book);
        }
        anyhow::bail!("texture {hash:#010x} refers on without end")
    }

    fn mesh(&mut self, edb: &Edb, reference: u32) -> Result<Arc<Vec<MeshBatch>>> {
        let key = (edb.header.hash, reference);
        if let Some(mesh) = self.meshes.get(&key) {
            return Ok(mesh.clone());
        }
        let index = edb
            .entity_reference_index(reference)?
            .with_context(|| format!("effect mesh {reference:#010x} is absent"))?;
        let geometry = edb.entity_geometry_at(index)?;
        let mesh = geometry
            .batches
            .iter()
            .map(|batch| {
                let first = batch.first_index as usize;
                let corners = geometry
                    .indices
                    .get(first..first + batch.index_count as usize)
                    .context("effect mesh is outside its indices")?
                    .iter()
                    .map(|&index| geometry.vertices[index as usize])
                    .collect();
                Ok(MeshBatch {
                    book: self.book(edb, geometry.texture_bindings[batch.binding_index])?,
                    blend: match batch.transparency >> 8 {
                        1 => Blend::Add,
                        2 => Blend::Subtract,
                        _ => Blend::Alpha,
                    },
                    facing: match batch.entity_flags {
                        flags if flags & 4 != 0 => Facing::Viewer,
                        flags if flags & 1 != 0 => Facing::AboutLength,
                        _ => Facing::Fixed,
                    },
                    corners,
                })
            })
            .collect::<Result<_>>()
            .with_context(|| format!("effect mesh {reference:#010x}"))?;
        Ok(self.meshes.entry(key).or_insert(Arc::new(mesh)).clone())
    }

    fn particle(&mut self, edb: &Edb, reference: u32) -> Result<Arc<ParticleLook>> {
        let key = (edb.header.hash, reference);
        if let Some(particle) = self.particles.get(&key) {
            return Ok(particle.clone());
        }
        let source = edb.particle(reference)?;
        let looks: Vec<Look> = match &source.shape {
            ParticleShape::Sprite { textures } => textures
                .iter()
                .map(|&index| {
                    let texture = edb
                        .textures
                        .get(index)
                        .context("particle texture is out of range")?;
                    Ok(Look::Sprite(self.book(edb, texture.hash)?))
                })
                .collect::<Result<_>>()?,
            ParticleShape::Mesh { meshes } => meshes
                .iter()
                .map(|&mesh| Ok(Look::Mesh(self.mesh(edb, mesh)?)))
                .collect::<Result<_>>()?,
        };
        let look = Arc::new(ParticleLook {
            spec: Arc::new(spec(&source, looks.len())),
            blend: match source.flags {
                flags if flags & 0x8 != 0 => Blend::Add,
                flags if flags & 0x10 != 0 => Blend::Subtract,
                _ => Blend::Alpha,
            },
            sort_bias: source.sort_bias,
            looks,
            along: source.turn_flags & 1 != 0,
        });
        self.particles.insert(key, look.clone());
        Ok(look)
    }
}

fn spec(source: &effect::Particle, looks: usize) -> ParticleSpec {
    let mut keys: [Vec<Key>; CHANNELS] = Default::default();
    for key in &source.keys {
        // Extra speed and turning, which no effect here uses, stay out.
        if let Some(channel) = keys.get_mut(key.channel as usize) {
            channel.push(Key {
                percent: key.percent,
                value: key.value,
                slope: key.slope,
            });
        }
    }
    ParticleSpec {
        looks,
        stops_for_good: source.flags & 1 != 0,
        random_turn: [0x8, 0x10, 0x20]
            .map(|axis| source.flags & 2 != 0 && source.turn_flags & axis != 0),
        shared_size: source.flags & 0x40 != 0,
        delay_seconds: source.delay_seconds,
        seconds_per_tick: source.seconds_per_tick,
        producing_seconds: source.producing_seconds,
        start: source.start,
        size: source.size,
        velocity_add: source.velocity_add,
        velocity_multiply: source.velocity_multiply,
        angle_a: source.angle_a,
        angle_b: source.angle_b,
        speed: source.speed,
        life_seconds: source.life_seconds,
        per_tick: source.per_tick,
        most: source.most,
        stays_in_world: source.stays_in_world,
        keys,
    }
}

const _: () = assert!(GUNS == weapon_metadata::RESOURCE);
