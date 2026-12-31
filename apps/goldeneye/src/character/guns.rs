//! What each gun looks like and plays in a player's hands.
//!
//! Its parts and its clips come from the scripts its own modes start, found with
//! the disc's weapon tables.
use super::{GUNS, gun_model::GunLook};
use crate::{
    game::original_gun::{has_launcher, weapon_tables},
    mission::resource,
};
use anyhow::{Context, Result};
use ge_assets::{
    edb::Edb,
    resource::GameAssets,
    weapon_static::{ARMS_RESOURCE, ActionClip, MappingKind, WeaponTables, arms, parts},
};
use ge_core::combat::{GunId, SwitchProgress};

pub(super) const BODY_ANIMATIONS: u32 = 0x0102_0017;
const ANIMATIONS_LIMIT: u32 = 64 * 1024 * 1024;

/// What a player does with the gun this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Grip {
    pub gun: Option<GunId>,
    /// From 0 at the hip to 1 at the eye.
    pub raised: f32,
    /// Shots so far; a change means the gun fired.
    pub shots: u64,
    pub switch: Option<SwitchProgress>,
    /// Seconds into a running reload.
    pub reload: Option<f32>,
    /// No rounds in the magazine.
    pub empty: bool,
    /// Seconds since the character was hit. Only enemies show it.
    pub hit: Option<f32>,
}

/// What the gun last did.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Shots {
    seen: u64,
    gun: Option<GunId>,
    pub since: Option<f32>,
    reloading: bool,
    /// The running or last reload began without rounds in the magazine.
    pub emptied: bool,
}

impl Shots {
    pub fn step(&mut self, grip: &Grip, seconds: f32) {
        self.since = if grip.shots > self.seen {
            Some(0.)
        } else {
            // Another gun has not fired yet.
            let since = self.since.filter(|_| grip.gun == self.gun);
            since.map(|since| since + seconds)
        };
        self.gun = grip.gun;
        self.seen = grip.shots;
        if grip.reload.is_some() && !self.reloading {
            self.emptied = grip.empty;
        }
        self.reloading = grip.reload.is_some();
    }
}

/// A gun's first-person clips.
pub(super) struct ArmsPlan {
    /// Standing to running, by key.
    pub idle: Vec<ActionClip>,
    pub aimed: u32,
    pub fire: [u32; 2],
    pub reload: u32,
    pub lower: u32,
    pub raise: u32,
}

/// A gun's third-person clips, each standing and crouched.
pub(super) struct BodyPlan {
    pub poses: [u32; 2],
    pub fire: [u32; 2],
    pub reload: [u32; 2],
}

/// The files that say what a gun plays.
pub struct GunFiles {
    tables: WeaponTables,
    pub(super) arms: Edb,
    pub(super) body: Edb,
    /// Every gun's parts.
    pub(super) guns: Edb,
}

impl GunFiles {
    pub fn load(assets: &mut GameAssets) -> Result<Self> {
        Ok(Self {
            tables: weapon_tables(assets)?,
            arms: resource::load(assets, ARMS_RESOURCE, ANIMATIONS_LIMIT)?,
            body: resource::load(assets, BODY_ANIMATIONS, ANIMATIONS_LIMIT)?,
            guns: resource::load(assets, GUNS, ANIMATIONS_LIMIT)?,
        })
    }

    /// The gun built of its parts, or its single plain mesh if they cannot be
    /// read.
    pub(super) fn look(&self, gun: GunId) -> GunLook {
        let read = || -> Result<GunLook> {
            let script = |general| {
                self.tables
                    .parts_script(gun.inventory_key, general, has_launcher(gun))?
                    .map(|script| parts::gun_script(&self.guns, script))
                    .transpose()
            };
            Ok(GunLook {
                mesh: gun.inventory_key,
                attachments: gun.attachments,
                idle: script(parts::PARTS_IDLE)?.context("the gun has no parts")?,
                empty: script(parts::PARTS_EMPTY)?,
                fire: script(parts::PARTS_FIRE)?,
                reload: script(parts::PARTS_RELOAD)?,
                empty_reload: script(parts::PARTS_EMPTY_RELOAD)?,
            })
        };
        read().unwrap_or_else(|error| {
            eprintln!(
                "gun {:#010x} is drawn as one plain mesh: {error:#}",
                gun.inventory_key
            );
            GunLook::plain(gun.inventory_key)
        })
    }

    pub(super) fn arms_plan(&self, gun: GunId) -> Result<ArmsPlan> {
        let clips = |general| self.clips(&self.arms, gun, general, MappingKind::FirstPerson);
        let clip = |general| first(clips(general)?);
        Ok(ArmsPlan {
            idle: clips(arms::IDLE)?,
            aimed: clip(arms::AIMED_IDLE)?,
            fire: [clip(arms::FIRE)?, clip(arms::AIMED_FIRE)?],
            reload: clip(arms::RELOAD)?,
            lower: clip(arms::LOWER)?,
            raise: clip(arms::RAISE)?,
        })
    }

    pub(super) fn body_plan(&self, gun: GunId) -> Result<BodyPlan> {
        let both = |general| -> Result<[u32; 2]> {
            let clip = |kind| first(self.clips(&self.body, gun, general, kind)?);
            Ok([
                clip(MappingKind::ThirdPerson)?,
                clip(MappingKind::ThirdPersonSecondary)?,
            ])
        };
        Ok(BodyPlan {
            poses: both(arms::IDLE)?,
            fire: both(arms::FIRE)?,
            reload: both(arms::RELOAD)?,
        })
    }

    fn clips(
        &self,
        file: &Edb,
        gun: GunId,
        general: u32,
        kind: MappingKind,
    ) -> Result<Vec<ActionClip>> {
        self.tables
            .action_clips(file, gun.inventory_key, general, has_launcher(gun), kind)
            .with_context(|| format!("general mode {general:#010x}"))
    }
}

fn first(clips: Vec<ActionClip>) -> Result<u32> {
    Ok(clips.first().context("an action has no clip")?.animation)
}

/// The P99's, for a gun whose own cannot be read. The references were read off
/// the disc by hand.
pub(super) fn fallback_arms() -> ArmsPlan {
    let clip = |animation, key| ActionClip { animation, key };
    ArmsPlan {
        idle: vec![
            clip(0x8300_000b, 0.),
            clip(0x8300_000b, 0.5),
            clip(0x8300_009b, 0.7),
            clip(0x8300_0099, 1.),
        ],
        aimed: 0x8300_009c,
        fire: [0x8300_0095, 0x8300_0098],
        reload: 0x8300_0097,
        lower: 0x8300_0006,
        raise: 0x8300_0005,
    }
}

pub(super) fn fallback_body() -> BodyPlan {
    BodyPlan {
        poses: [0x8300_004b, 0x8300_0068],
        fire: [0x8300_004c, 0x8300_0069],
        reload: [0x8300_004d, 0x8300_006a],
    }
}

pub(super) const P99: GunId = GunId {
    inventory_key: 0x0200_016e,
    attachments: 0,
};

/// Load something for each gun, or its fallback, and say when that happens.
pub(super) fn each<P, T>(
    guns: &[GunId],
    what: &str,
    plan: impl Fn(GunId) -> Result<P>,
    fallback: impl Fn() -> P,
    mut load: impl FnMut(GunId, P) -> Result<T>,
) -> Result<Vec<(GunId, T)>> {
    guns.iter()
        .map(|&gun| {
            let own = plan(gun).and_then(|plan| load(gun, plan));
            let loaded = own.or_else(|error| {
                eprintln!(
                    "gun {:#010x} looks like a P99 {what}: {error:#}",
                    gun.inventory_key
                );
                load(P99, fallback())
            })?;
            Ok((gun, loaded))
        })
        .collect()
}

/// The entry for the gun in hand, or the first.
pub(super) fn held<T>(guns: &[(GunId, T)], gun: Option<GunId>) -> Result<usize> {
    let at = guns.iter().position(|(id, _)| Some(*id) == gun);
    anyhow::ensure!(!guns.is_empty(), "no guns of {GUNS:#010x} are loaded");
    Ok(at.unwrap_or(0))
}
