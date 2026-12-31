//! One player's guns in the live mission.
//!
//! The rules and numbers are `ge_core::combat`'s, not the original's. Only the
//! fire and reload buttons follow the original presets.
use anyhow::Result;
use ge_core::{
    collision::world::{StoredBounds, select_loaded_world},
    combat::{
        Accuracy, Ammo, Arsenal, Body, Controls, Gun, Shot, ShotEnd, Sights, Steadiness,
        StepEvents, resolve_shot,
    },
    input::{Buttons, ControlDevice},
};
use serde::Serialize;

use super::{
    live_input::Presses,
    presentation::{AimPoint, CameraSnapshot},
};
use crate::{gameplay_input::aim::Raised, mission::MissionContext, world_line::LineSnapshot};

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
    /// Frames spent aiming down the sights.
    pub aimed_frames: u64,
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
    sights: Sights,
    accuracy: Accuracy,
    presses: Presses,
    impacts: Impacts,
    events: StepEvents,
    evidence: Evidence,
}

impl LiveWeapon {
    /// Replaces everything carried, as on a spawn.
    pub fn equip(&mut self, guns: Arsenal) {
        self.guns = guns;
        self.accuracy = Accuracy::default();
        self.evidence.ammo = self.ammo();
    }

    /// What the player carries, for pickups and drops.
    #[expect(dead_code, reason = "Weapon pickups will use it.")]
    pub fn guns_mut(&mut self) -> &mut Arsenal {
        &mut self.guns
    }

    /// Raises or lowers the gun, after [`Self::step`]. `steady` is false for a
    /// player who cannot aim now, and `push` is how far the move stick is
    /// pushed, from 0 to 1.
    pub fn aim(
        &mut self,
        held: Option<(ControlDevice, Buttons)>,
        steady: bool,
        push: f32,
        dt: f32,
    ) {
        let pressed = held.is_some_and(|(device, held)| held.contains(aim_button(device)));
        let gun = self
            .guns
            .held()
            .filter(|_| pressed && steady && self.guns.ready());
        self.sights.step(gun.map(|gun| gun.spec().aimed_view), dt);
        self.evidence.aimed_frames += u64::from(self.sights.aiming());
        if let Some(numbers) = self.steadiness() {
            let push = if steady { push } else { 1. };
            self.accuracy.step(&numbers, push, self.events.fired, dt);
        }
    }

    fn steadiness(&self) -> Option<Steadiness> {
        let spec = self.guns.held()?.spec();
        Some(if self.sights.aiming() {
            spec.aimed
        } else {
            spec.hip
        })
    }

    /// How steady the gun is, from 0 to 1, for the reticle's arms. `None`
    /// without a gun.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "The match display will draw it.")
    )]
    pub fn accuracy(&self) -> Option<f32> {
        Some(self.accuracy.value(&self.steadiness()?))
    }

    pub fn raised(&self) -> Raised {
        Raised {
            aiming: self.sights.aiming(),
            zoom: self.sights.zoom(),
        }
    }

    /// A gun is in hand and neither reloading nor being switched.
    pub fn ready(&self) -> bool {
        self.guns.ready()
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
        let controls = controls(held, &self.presses);
        if held.is_some_and(|(device, _)| self.presses.pressed(held, switch_button(device))) {
            self.guns.switch_next();
        }
        self.presses.end_frame(held);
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
        let known = level.is_ok();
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
            // Without the level, nothing says the shot met nothing.
            ShotEnd::Miss => self.evidence.misses += u64::from(known),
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

/// Aim, from the same presets. The right mouse button is the Remote's Z and a
/// generic pad's left trigger the Classic's ZL.
const fn aim_button(device: ControlDevice) -> Buttons {
    match device {
        ControlDevice::Remote => Buttons::Z,
        ControlDevice::Classic => Buttons::ZL,
        ControlDevice::GameCube => Buttons::L,
    }
}

/// Next weapon. Authored: which button the original presets use for it has not
/// been read. It is the 1 key, a generic pad's top face button and the
/// GameCube's Y.
const fn switch_button(device: ControlDevice) -> Buttons {
    match device {
        ControlDevice::Remote | ControlDevice::Classic => Buttons::ONE_X,
        ControlDevice::GameCube => Buttons::TWO_Y,
    }
}

fn controls(held: Option<(ControlDevice, Buttons)>, presses: &Presses) -> Controls {
    let Some((device, buttons_held)) = held else {
        return Controls::default();
    };
    let (fire, reload) = buttons(device);
    Controls {
        fire_pressed: presses.pressed(held, fire),
        fire_held: buttons_held.contains(fire),
        // The GameCube preset reads its face buttons only while Z is up.
        reload_pressed: presses.pressed(held, reload)
            && !(matches!(device, ControlDevice::GameCube) && buttons_held.contains(Buttons::ZR)),
    }
}

/// Distance to the static level along a shot, from the maps of `context`.
/// The level does not block the way between two points.
pub(super) fn clear_line(context: &MissionContext, from: [f32; 3], to: [f32; 3]) -> bool {
    let delta: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    matches!(level_parameter(context, from, delta), Ok(None))
}

fn level_distance(context: &MissionContext, shot: &Shot) -> Result<Option<f32>> {
    let delta = shot.direction.map(|value| value * shot.range);
    let parameter = level_parameter(context, shot.origin, delta)?;
    Ok(parameter.map(|parameter| parameter * shot.range))
}

/// How far along `delta` the level is met, from 0 to 1.
fn level_parameter(
    context: &MissionContext,
    origin: [f32; 3],
    delta: [f32; 3],
) -> Result<Option<f32>> {
    let maps = context.trigger_maps()?;
    let selected = select_loaded_world(maps.len(), origin, |index| {
        let bits = maps[index].data.descriptor.declared_bounds_bits;
        Ok(StoredBounds {
            minimum: bits[0].map(f32::from_bits),
            maximum: bits[1].map(f32::from_bits),
        })
    })?;
    let Some(index) = selected else {
        return Ok(None);
    };
    let map = &maps[index];
    let line = LineSnapshot {
        origin,
        delta,
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: LINE_FILTER_SLOT,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    };
    crate::world_line::map_parameter(map.source, map.data.descriptor.stored_hash, &line)
}

#[cfg(test)]
#[path = "tests/live_weapon.rs"]
mod tests;
