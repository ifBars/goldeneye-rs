//! One player's guns in the live mission.
//!
//! The rules and numbers are `ge_core::combat`'s, not the original's. Only the
//! fire and reload buttons follow the original presets.
use anyhow::Result;
use ge_core::{
    collision::world::{StoredBounds, select_loaded_world},
    combat::{
        Ammo, Arsenal, Body, Controls, Gun, GunId, Shot, ShotEnd, StepEvents, WeaponSpec,
        resolve_shot,
    },
    input::{Buttons, ControlDevice},
};
use serde::Serialize;

use super::presentation::{AimPoint, CameraSnapshot};
use crate::{mission::MissionContext, world_line::LineSnapshot};

/// Seconds an impact mark stays on screen.
const IMPACT_SECONDS: f32 = 0.6;
const MAX_IMPACTS: usize = 8;
/// The grenade line's component filter, the only original line caller read.
const LINE_FILTER_SLOT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub(crate) struct Evidence {
    pub shots: u64,
    pub world_hits: u64,
    pub player_hits: u64,
    pub misses: u64,
    /// Shots whose level query failed; they pass through walls.
    pub level_query_failures: u64,
    pub reloads: u64,
    pub ammo: Option<Ammo>,
}

/// World points of recent shots and the seconds each has left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Impacts([Option<([f32; 3], f32)>; MAX_IMPACTS]);

impl Impacts {
    fn add(&mut self, point: [f32; 3]) {
        self.0.rotate_right(1);
        self.0[0] = Some((point, IMPACT_SECONDS));
    }

    fn age(&mut self, dt: f32) {
        for slot in &mut self.0 {
            *slot = slot
                .map(|(point, left)| (point, left - dt))
                .filter(|(_, left)| *left > 0.);
        }
    }

    pub fn points(&self) -> impl Iterator<Item = [f32; 3]> + '_ {
        self.0.iter().flatten().map(|(point, _)| *point)
    }
}

/// The committed view a shot leaves from.
#[derive(Debug, Clone, Copy)]
pub(super) struct View {
    pub camera: CameraSnapshot,
    /// `None` when the pointer is off the screen: nothing is aimed at.
    pub aim: Option<AimPoint>,
    pub aspect: f32,
}

#[derive(Default)]
pub(super) struct LiveWeapon {
    guns: Arsenal,
    /// Buttons down in the last frame that ran. `None` after a pause: whatever
    /// is down then was pressed for something else.
    previous: Option<Buttons>,
    impacts: Impacts,
    events: StepEvents,
    evidence: Evidence,
}

impl LiveWeapon {
    /// Replaces everything carried with one fresh, loaded weapon.
    pub fn give(&mut self, spec: WeaponSpec) -> Result<()> {
        // A weapon that did not come from the guns sheet has no key.
        let id = GunId {
            inventory_key: 0,
            attachments: 0,
        };
        self.equip(Arsenal::new(vec![Gun::full(id, spec)?])?);
        Ok(())
    }

    /// Replaces everything carried, as on a spawn.
    pub fn equip(&mut self, guns: Arsenal) {
        self.guns = guns;
        self.evidence.ammo = self.ammo();
    }

    /// What the player carries, for pickups and drops.
    #[expect(dead_code, reason = "Weapon pickups will use it.")]
    pub fn guns_mut(&mut self) -> &mut Arsenal {
        &mut self.guns
    }

    pub fn armed(&self) -> bool {
        self.guns.held().is_some()
    }

    pub fn ammo(&self) -> Option<Ammo> {
        self.guns.held().map(Gun::ammo)
    }

    /// What the latest step did, for sounds and animation.
    #[expect(dead_code, reason = "The mission sound queue will read it.")]
    pub fn events(&self) -> StepEvents {
        self.events
    }

    pub fn evidence(&self) -> Evidence {
        self.evidence
    }

    pub fn impacts(&self) -> Impacts {
        self.impacts
    }

    /// Reads one frame of buttons and returns the shot that leaves, if any.
    /// `held` is `None` when the player read no input this frame.
    pub fn step(
        &mut self,
        shooter: usize,
        held: Option<(ControlDevice, Buttons)>,
        view: Option<View>,
        dt: f32,
    ) -> Result<Option<Shot>> {
        self.impacts.age(dt);
        self.events = StepEvents::default();
        let controls = controls(held, self.previous);
        if switch_pressed(held, self.previous) {
            self.guns.switch_next();
        }
        self.previous = held.map(|(_, buttons)| buttons);
        // Without an aim point the trigger does nothing, but a reload runs on.
        let aimed = view.and_then(|view| Some((view, view.aim?)));
        let controls = if aimed.is_some() {
            controls
        } else {
            Controls {
                fire_pressed: false,
                fire_held: false,
                ..controls
            }
        };
        self.events = self.guns.step(controls, dt);
        let StepEvents {
            fired,
            reload_started,
            ..
        } = self.events;
        self.evidence.reloads += u64::from(reload_started);
        self.evidence.ammo = self.ammo();
        let (Some((view, aim)), true, Some(gun)) = (aimed, fired, self.guns.held()) else {
            return Ok(None);
        };
        self.evidence.shots += 1;
        let spec = gun.spec();
        Ok(Some(Shot {
            shooter,
            origin: view.camera.view.eye,
            direction: aim.direction(&view.camera, view.aspect)?,
            range: spec.range,
            damage: spec.damage,
        }))
    }

    /// Finds what a shot from [`Self::step`] met and marks it. Resolve every
    /// player's shot against the same bodies before applying any damage.
    pub fn resolve(
        &mut self,
        context: &MissionContext,
        shot: &Shot,
        bodies: &[(usize, Body)],
    ) -> ShotEnd {
        let level = level_distance(context, shot);
        self.land(shot, level, bodies)
    }

    fn land(
        &mut self,
        shot: &Shot,
        level: Result<Option<f32>>,
        bodies: &[(usize, Body)],
    ) -> ShotEnd {
        let level = level.unwrap_or_else(|error| {
            if self.evidence.level_query_failures == 0 {
                eprintln!("A shot could not be tested against the level: {error:#}");
            }
            self.evidence.level_query_failures += 1;
            None
        });
        let end = resolve_shot(shot, level, bodies);
        match end {
            ShotEnd::Player(hit) => {
                self.evidence.player_hits += 1;
                self.impacts.add(hit.point);
            }
            ShotEnd::World { point, .. } => {
                self.evidence.world_hits += 1;
                self.impacts.add(point);
            }
            ShotEnd::Miss => self.evidence.misses += 1,
        }
        end
    }
}

/// Fire and reload buttons of the fresh profile's preset for each device
/// (`7c300002`, `7c300011`, `7c300017`). A mouse click is the Remote's B and
/// the R key its Minus; a generic pad's right trigger is the Classic's ZR and
/// its left face button the Classic's y.
const fn buttons(device: ControlDevice) -> (Buttons, Buttons) {
    match device {
        ControlDevice::Remote => (Buttons::B, Buttons::MINUS),
        ControlDevice::Classic => (Buttons::ZR, Buttons::TWO_Y),
        ControlDevice::GameCube => (Buttons::R, Buttons::B),
    }
}

/// Next weapon. Authored: which button the original presets use for it has not
/// been read. It is the 1 key, a generic pad's top face button and the
/// GameCube's Y.
fn switch_pressed(held: Option<(ControlDevice, Buttons)>, previous: Option<Buttons>) -> bool {
    let Some((device, held)) = held else {
        return false;
    };
    let button = match device {
        ControlDevice::Remote | ControlDevice::Classic => Buttons::ONE_X,
        ControlDevice::GameCube => Buttons::TWO_Y,
    };
    held.contains(button) && !previous.unwrap_or(held).contains(button)
}

fn controls(held: Option<(ControlDevice, Buttons)>, previous: Option<Buttons>) -> Controls {
    let Some((device, held)) = held else {
        return Controls::default();
    };
    let (fire, reload) = buttons(device);
    let before = previous.unwrap_or(held);
    let pressed = |button| held.contains(button) && !before.contains(button);
    Controls {
        fire_pressed: pressed(fire),
        fire_held: held.contains(fire),
        // The GameCube preset reads its face buttons only while Z is up.
        reload_pressed: pressed(reload)
            && !(matches!(device, ControlDevice::GameCube) && held.contains(Buttons::ZR)),
    }
}

/// Distance to the static level along a shot, from the maps of `context`.
fn level_distance(context: &MissionContext, shot: &Shot) -> Result<Option<f32>> {
    let maps = context.trigger_maps()?;
    let selected = select_loaded_world(maps.len(), shot.origin, |index| {
        let bits = maps[index].data.descriptor.declared_bounds_bits;
        Ok(StoredBounds {
            minimum: bits[0].map(f32::from_bits),
            maximum: bits[1].map(f32::from_bits),
        })
    })?;
    let line = LineSnapshot {
        origin: shot.origin,
        delta: shot.direction.map(|value| value * shot.range),
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: LINE_FILTER_SLOT,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    };
    let level = match selected.map(|index| &maps[index]) {
        Some(map) => {
            crate::world_line::map_parameter(map.source, map.data.descriptor.stored_hash, &line)?
        }
        None => None,
    };
    let prop = context.props().line(context, &line)?;
    let nearest = [level, prop].into_iter().flatten().reduce(f32::min);
    Ok(nearest.map(|parameter| parameter * shot.range))
}

#[cfg(test)]
#[path = "tests/live_weapon.rs"]
mod tests;
