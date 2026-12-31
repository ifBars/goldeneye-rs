//! Which source sounds a cue plays. A cue is listed only once its sounds have
//! been identified in the supported edition; the rest use stand-ins.
use std::collections::BTreeMap;

use ge_assets::weapon_metadata::WeaponSounds;
use ge_core::sound::Cue;

const LAND: u32 = 0x2d70_06fd;
const CLOCK: u32 = 0x2d70_24d5;
const HARD_LAND: u32 = 0x2d70_15a9;
/// Left and right steps and wall hits of the default surface, which most
/// textures use. Other surfaces have their own, not chosen here yet.
const STEPS: [u32; 2] = [0x2d70_03f9, 0x2d70_03fb];
const WALL_HIT: [u32; 2] = [0x2d70_113e, 0x2d70_113f];
/// A round striking a local player, and that player's grunt.
const STRUCK: u32 = 0x2d70_0730;
const HURT: u32 = 0x2d70_0701;
/// The default pistol's shorter reload, as source animation frames.
const PISTOL_RELOAD: [(u32, u32); 4] = [
    (18, 0x2d70_0ae4),
    (21, 0x2d70_0ae2),
    (28, 0x2d70_0ae5),
    (31, 0x2d70_0ae6),
];
const ANIMATION_RATE: f32 = 30.;
/// The default pistol's row in the guns sheet.
const DEFAULT_WEAPON: u32 = 0x4b00_0009;

/// Sounds by weapon, empty until the worker has read them.
#[derive(Default)]
pub(super) struct Choices {
    pub weapons: BTreeMap<u32, WeaponSounds>,
}

impl Choices {
    /// All of these belong to the cue, each after its delay in seconds. Empty
    /// for a cue without known sounds.
    pub fn timed(&self, cue: Cue) -> Vec<(f32, u32)> {
        if let Cue::Reload { weapon } = cue
            && self.is_default(weapon)
        {
            return PISTOL_RELOAD
                .map(|(frame, sound)| (frame as f32 / ANIMATION_RATE, sound))
                .into();
        }
        self.sounds(cue)
            .into_iter()
            .map(|sound| (0., sound))
            .collect()
    }

    fn sounds(&self, cue: Cue) -> Vec<u32> {
        match cue {
            Cue::Shot { weapon } => self
                .weapon(weapon)
                .map_or_else(Vec::new, |row| row.split_screen_shot.clone()),
            Cue::DryFire { weapon } => self.one(weapon, |row| row.dry_fire),
            Cue::Reload { weapon } => self.one(weapon, |row| row.simple_reload),
            Cue::PlayerHit => vec![STRUCK, HURT],
            Cue::Pickup { item } => self.one(item, |row| row.weapon_pickup),
            Cue::PickupAmmunition { item } => self.one(item, |row| row.ammunition_pickup),
            Cue::Footstep { left } => vec![STEPS[usize::from(!left)]],
            Cue::WorldHit => WALL_HIT.into(),
            Cue::Land { hard: false } => vec![LAND],
            Cue::Land { hard: true } => vec![LAND, HARD_LAND],
            Cue::MatchClock => vec![CLOCK],
            Cue::Resource { sound } => vec![sound],
            _ => Vec::new(),
        }
    }

    /// Worth decoding before the first of them is heard.
    pub fn preload(&self, weapon: u32) -> Vec<u32> {
        [
            Cue::Shot { weapon },
            Cue::DryFire { weapon },
            Cue::Reload { weapon },
            Cue::PlayerHit,
            Cue::WorldHit,
            Cue::Footstep { left: true },
            Cue::Footstep { left: false },
            Cue::Pickup { item: weapon },
            Cue::PickupAmmunition { item: weapon },
            Cue::Land { hard: true },
            Cue::MatchClock,
        ]
        .into_iter()
        .flat_map(|cue| self.timed(cue))
        .map(|(_, sound)| sound)
        .collect()
    }

    fn is_default(&self, weapon: u32) -> bool {
        weapon == DEFAULT_WEAPON || !self.weapons.contains_key(&weapon)
    }

    fn one(&self, weapon: u32, column: fn(&WeaponSounds) -> Option<u32>) -> Vec<u32> {
        self.weapon(weapon).and_then(column).into_iter().collect()
    }

    /// Unknown weapons, such as the stand-in one, sound like the default pistol.
    fn weapon(&self, key: u32) -> Option<&WeaponSounds> {
        self.weapons
            .get(&key)
            .or_else(|| self.weapons.get(&DEFAULT_WEAPON))
    }
}
