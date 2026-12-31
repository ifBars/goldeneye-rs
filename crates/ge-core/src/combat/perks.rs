//! The loadout perks that change a number, and what they do to damage.
use super::{Handling, Shells, Steadiness, WeaponSpec};
use serde::Serialize;

const MAGAZINE: f32 = 1.25;
const RELOAD_SPEED: f32 = 1.25;
const BULLETS_DEALT: f32 = 1.15;
const ARMOR: f32 = 0.85;
const BOOSTER: f32 = 0.9;
const PACE: f32 = 1.1;
const STEADIER: f32 = 1.1;

/// What did the damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Bullet {
        head: bool,
    },
    /// Blasts, and rounds that explode where they hit.
    Explosion,
    Melee,
    Fall,
}

/// What one player's loadout brings besides guns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Perks {
    pub hi_cap_magazine: bool,
    pub heavy_hitter: bool,
    pub reactive_armor: bool,
    pub speed_loader: bool,
    pub light_foot: bool,
    pub snap_shot: bool,
    pub bio_booster: bool,
}

const fn when(on: bool, factor: f32) -> f32 {
    if on { factor } else { 1. }
}

impl Perks {
    /// Times the damage this player does to others.
    pub fn dealt(&self, cause: Cause) -> f32 {
        let bullet = matches!(cause, Cause::Bullet { .. });
        when(self.heavy_hitter && bullet, BULLETS_DEALT)
    }

    /// Times the damage this player takes.
    pub fn taken(&self, cause: Cause) -> f32 {
        let armored = matches!(cause, Cause::Bullet { .. } | Cause::Explosion);
        when(self.reactive_armor && armored, ARMOR) * when(self.bio_booster, BOOSTER)
    }

    /// Times every walking speed.
    pub fn pace(&self) -> f32 {
        when(self.light_foot, PACE)
    }

    /// Aimed and from the hip.
    pub fn steadied(&self, numbers: Steadiness) -> Steadiness {
        numbers.scaled(when(self.snap_shot, STEADIER))
    }

    /// A gun's numbers in this player's hands.
    pub(super) fn fitted(&self, spec: WeaponSpec) -> WeaponSpec {
        let magazine = if self.hi_cap_magazine {
            (spec.magazine as f32 * MAGAZINE).round() as u32
        } else {
            spec.magazine
        };
        let speed = when(self.speed_loader, RELOAD_SPEED);
        let times = spec.handling;
        WeaponSpec {
            magazine,
            handling: Handling {
                load: times.load / speed,
                reload: times.reload / speed,
                shells: times.shells.map(|shells| Shells {
                    start: shells.start / speed,
                    load: shells.load / speed,
                    next: shells.next / speed,
                    finish: shells.finish / speed,
                }),
                ..times
            },
            ..spec
        }
    }
}
