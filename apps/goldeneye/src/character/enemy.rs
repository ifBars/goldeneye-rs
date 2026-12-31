//! The mission's enemies as characters.
//!
//! An enemy moves like another player's character, with the original's enemy
//! clips where they are known: standing guard, walking a path, aiming, shooting
//! and flinching. Which clip follows which is a native stand-in.
use super::{
    Animator, DressedSkin, Grip, GunFiles, MAXIMUM_BONES, Model, Placement, SkinSource, Stance,
    load_clip, select_all,
};
use crate::{
    game::enemies::{Part, Seen},
    mission::resource,
};
use anyhow::{Context, Result};
use ge_assets::{
    actor_definitions::{Budget, Definitions},
    character::CATALOG_RESOURCE,
    edb::Edb,
    resource::GameAssets,
};
use ge_core::enemies::Mood;
use ge_render::{Clear, GpuScene, ViewTarget};
use std::collections::HashMap;

const ANIMATIONS: u32 = 0x0103_000d;
const LIMIT: u32 = 64 * 1024 * 1024;
/// Two of the three clips the original picks from for a guard.
const GUARD: [u32; 2] = [0x8300_00d4, 0x8300_00d5];
const PATROL: u32 = 0x8300_00fa;
const AIM: u32 = 0x8300_0072;
const FIRE: u32 = 0x8300_006f;
/// In the players' file. The original picks by the side that was hit.
const FLINCH: u32 = 0x0300_01af;

/// A model for each kind of enemy the level can bring. One that cannot load is
/// left out, and the log says so.
pub fn load_enemies(assets: &mut GameAssets, parts: &[Part]) -> Result<Vec<(Part, Model)>> {
    if parts.is_empty() {
        return Ok(Vec::new());
    }
    let files = GunFiles::load(assets)?;
    let animations = resource::load(assets, ANIMATIONS, LIMIT)?;
    let catalog = resource::load(assets, CATALOG_RESOURCE, LIMIT)?;
    let definitions = Definitions::read(&catalog, Budget::default())?;
    let mut models = Vec::new();
    for (index, &part) in parts.iter().enumerate() {
        let mut load = || {
            let body = body(&definitions, part.definition)?;
            let guard = GUARD[index % GUARD.len()];
            enemy(assets, &files, &animations, &body, part, guard)
        };
        match load() {
            Ok(model) => models.push((part, model)),
            Err(error) => eprintln!(
                "enemy {:#010x} unavailable; drawing a box figure: {error:#}",
                part.definition
            ),
        }
    }
    Ok(models)
}

fn body(definitions: &Definitions<'_>, key: u32) -> Result<SkinSource> {
    for index in 0..definitions.primary_count().unwrap_or(0) {
        let row = definitions.primary(index)?;
        if row.key() == key {
            return source(row.words());
        }
    }
    anyhow::bail!("the character definition is absent")
}

/// Word 6 is the file, 7 to 9 its skins, and 10 to 12 a texture for each.
pub(super) fn source(words: &[u32]) -> Result<SkinSource> {
    let present = |word: u32| (word != 0 && word != u32::MAX).then_some(word);
    let word = |at: usize| words.get(at).copied().and_then(present);
    let skins: Vec<_> = (0..3)
        .filter_map(|slot| {
            Some(DressedSkin {
                skin: word(7 + slot)?,
                texture: word(10 + slot),
            })
        })
        .collect();
    anyhow::ensure!(!skins.is_empty(), "the character has no skins");
    Ok(SkinSource {
        resource: word(6).context("the character has no model")?,
        skins,
    })
}

fn enemy(
    assets: &mut GameAssets,
    files: &GunFiles,
    animations: &Edb,
    body: &SkinSource,
    part: Part,
    guard: u32,
) -> Result<Model> {
    let mut model = Model::load(assets, files, &[part.gun], body)?;
    let edb = assets.load_edb(&format!("0x{:08x}", body.resource))?;
    let skins = select_all(&edb, body)?;
    let (skin, _) = skins.first().context("the character has no skins")?;
    debug_assert!(skin.bone_count() <= MAXIMUM_BONES);
    let own = |reference| load_clip(&edb, skin, animations, reference);
    model.calm = Some([own(guard)?, own(PATROL)?]);
    model.flinch = Some(load_clip(&edb, skin, &files.body, FLINCH)?);
    for (_, set) in &mut model.guns {
        set.poses[0] = own(AIM)?;
        set.fire[0] = own(FIRE)?;
    }
    Ok(model)
}

struct Drawn {
    kind: usize,
    scene: GpuScene,
    animator: Animator,
}

/// The enemies on the GPU, each with a scene of its own while it exists.
pub struct DrawnEnemies {
    kinds: Vec<(Part, Model)>,
    format: wgpu::TextureFormat,
    present: HashMap<u32, Drawn>,
    /// Scenes of enemies that are gone, for the next of their kind.
    spare: Vec<(usize, GpuScene)>,
}

impl DrawnEnemies {
    pub fn new(kinds: Vec<(Part, Model)>, format: wgpu::TextureFormat) -> Self {
        Self {
            kinds,
            format,
            present: HashMap::new(),
            spare: Vec::new(),
        }
    }

    /// Whether [`Self::encode`] draws this enemy.
    pub fn draws(&self, id: u32) -> bool {
        self.present.contains_key(&id)
    }

    /// Pose everyone `seconds` after the last update. Call it once a frame,
    /// before the frame's encoder is submitted.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enemies: &[Seen],
        seconds: f32,
    ) -> Result<()> {
        let gone: Vec<_> = self
            .present
            .keys()
            .copied()
            .filter(|id| enemies.iter().all(|enemy| enemy.id != *id))
            .collect();
        for id in gone {
            if let Some(drawn) = self.present.remove(&id) {
                self.spare.push((drawn.kind, drawn.scene));
            }
        }
        for enemy in enemies {
            if !self.present.contains_key(&enemy.id) {
                let Some(kind) = self
                    .kinds
                    .iter()
                    .position(|(part, _)| Some(*part) == enemy.part)
                else {
                    continue;
                };
                let scene = match self.spare.iter().position(|(spare, _)| *spare == kind) {
                    Some(at) => self.spare.swap_remove(at).1,
                    None => {
                        let (_, set) = self.kinds[kind].1.guns.first().context("no gun")?;
                        set.rig.upload(device, queue, self.format)?
                    }
                };
                let animator = Animator::default();
                let drawn = Drawn {
                    kind,
                    scene,
                    animator,
                };
                self.present.insert(enemy.id, drawn);
            }
            let Some(drawn) = self.present.get_mut(&enemy.id) else {
                continue;
            };
            let vertices = drawn.animator.step(
                &self.kinds[drawn.kind].1,
                Placement {
                    position: enemy.position,
                    yaw: enemy.yaw,
                },
                stance(enemy),
                grip(enemy),
                seconds,
            )?;
            drawn.scene.update_vertices(queue, &vertices)?;
        }
        Ok(())
    }

    /// Draw everyone into one view of targets that already hold the level.
    pub fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        [color, depth]: [&wgpu::TextureView; 2],
        matrix: [f32; 16],
        view: ViewTarget,
    ) -> Result<()> {
        for drawn in self.present.values() {
            drawn.scene.update_view(queue, view.index, matrix)?;
            drawn
                .scene
                .encode_view(encoder, color, depth, Clear::Nothing, view);
        }
        Ok(())
    }
}

pub(super) fn stance(enemy: &Seen) -> Stance {
    match enemy.mood {
        _ if enemy.dead_seconds.is_some() => Stance::Dead,
        _ if enemy.crouched => Stance::Crouched,
        Mood::Calm => Stance::Calm,
        Mood::Combat => Stance::Standing,
    }
}

pub(super) fn grip(enemy: &Seen) -> Grip {
    Grip {
        gun: enemy.part.map(|part| part.gun),
        shots: enemy.shots.into(),
        reload: enemy.reload_seconds,
        hit: enemy.hit_seconds,
        ..Grip::default()
    }
}
