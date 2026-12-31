//! One player's guns in the live mission.
//!
//! The rules and numbers are `ge_core::combat`'s, not the original's. Only the
//! fire and reload buttons follow the original presets.
use anyhow::Result;
use ge_core::{
    combat::{
        Accuracy, Ammo, Arsenal, Board, Body, Controls, Falloff, Frag, Grenades, Gun, Handling,
        Melee, Perks, Rocket, Shot, ShotEnd, Sights, Spray, Steadiness, StepEvents, Toss,
        WeaponSpec, nearest_board, resolve_shot,
    },
    input::{Buttons, ControlDevice},
};
use serde::Serialize;

use super::{
    level_line,
    live_input::Presses,
    presentation::{AimPoint, CameraSnapshot},
};
use crate::{character::Grip, gameplay_input::aim::Raised, mission::MissionContext};

/// Changes the fire mode in the fresh profile's preset for every device.
const MODE_BUTTON: Buttons = Buttons::DPAD_UP;
/// Seconds an impact mark stays on screen.
const IMPACT_SECONDS: f32 = 0.6;
const MAX_IMPACTS: usize = 8;
/// Frag grenades handed out with the guns, as in every ordinary loadout.
const SPAWN_GRENADES: u32 = 2;
/// How far ahead a throw looks for a target.
const TARGET_REACH: f32 = 10.;

/// How a player stands this frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stance {
    /// False for a player who cannot aim now.
    pub steady: bool,
    /// How far the move stick is pushed, from 0 to 1.
    pub push: f32,
    pub crouched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub(crate) struct Evidence {
    pub shots: u64,
    /// Hits and misses count every pellet of a shotgun.
    pub world_hits: u64,
    pub player_hits: u64,
    pub misses: u64,
    /// Shots whose level query failed; they pass through walls.
    pub level_query_failures: u64,
    pub reloads: u64,
    /// Grenades that left the hand or went off in it.
    pub grenades: u64,
    pub melee_hits: u64,
    pub ammo: Option<Ammo>,
    /// The gun in hand's arm animation times.
    pub handling: Option<Handling>,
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
    grenades: Grenades,
    melee: Melee,
    /// What the throwing hand did in the latest step.
    toss: Option<Toss>,
    sights: Sights,
    accuracy: Accuracy,
    crouched: bool,
    /// The last shot, while its pellets are leaving.
    spray: Option<(Spray, WeaponSpec)>,
    /// Random draws so far.
    draws: u64,
    presses: Presses,
    impacts: Impacts,
    events: StepEvents,
    evidence: Evidence,
}

impl LiveWeapon {
    /// Replaces everything carried, as on a spawn.
    pub fn equip(&mut self, guns: Arsenal) {
        self.guns = guns;
        self.grenades = Grenades::new(SPAWN_GRENADES);
        self.toss = None;
        self.melee = Melee::default();
        self.spray = None;
        self.accuracy = Accuracy::default();
        self.note_gun();
    }

    /// Buttons down in the next frame count as already held.
    pub fn forget_presses(&mut self) {
        self.presses.end_frame(None);
    }

    fn note_gun(&mut self) {
        self.evidence.ammo = self.ammo();
        self.evidence.handling = self.guns.held().map(|gun| gun.spec().handling);
    }

    /// What the player carries, for pickups and drops.
    pub fn guns_mut(&mut self) -> &mut Arsenal {
        &mut self.guns
    }

    /// Raises or lowers the gun and steadies it, after [`Self::step`].
    pub fn aim(&mut self, held: Option<(ControlDevice, Buttons)>, stance: Stance, dt: f32) {
        let pressed = held.is_some_and(|(device, held)| held.contains(aim_button(device)));
        let gun = self
            .guns
            .held()
            .filter(|_| pressed && stance.steady && self.guns.ready());
        self.sights.step(gun.map(|gun| gun.spec().aimed_view), dt);
        self.evidence.aimed_frames += u64::from(self.sights.aiming());
        self.crouched = stance.crouched;
        if let Some(numbers) = self.steadiness() {
            let push = if stance.steady { stance.push } else { 1. };
            self.accuracy.step(&numbers, push, self.events.fired, dt);
        }
    }

    fn steadiness(&self) -> Option<Steadiness> {
        let spec = self.guns.held()?.spec();
        let numbers = spec.hip.blend(&spec.aimed, self.sights.amount());
        let numbers = self.guns.perks().steadied(numbers);
        Some(if self.crouched {
            numbers.scaled(spec.crouched_accuracy)
        } else {
            numbers
        })
    }

    /// How steady the gun is, from 0 to 1, for the reticle's arms. `None`
    /// without a gun.
    pub fn accuracy(&self) -> Option<f32> {
        Some(self.accuracy.value(&self.steadiness()?))
    }

    /// Whether the scope picture covers the view: a scoped gun is all the way
    /// up. It is centred on the aim point.
    #[expect(dead_code, reason = "The match display will draw it.")]
    pub fn scoped(&self) -> bool {
        self.sights.aiming()
            && self.sights.amount() >= 0.99
            && self
                .guns
                .held()
                .is_some_and(|gun| super::original_gun::scoped(gun.id()))
    }

    pub fn raised(&self) -> Raised {
        Raised {
            aiming: self.sights.aiming(),
            zoom: self.sights.zoom(),
            pace: self.perks().pace(),
        }
    }

    /// The hands are switching guns, throwing or hitting.
    pub fn busy(&self) -> bool {
        self.guns.switching() || self.grenades.busy() || self.melee.swinging()
    }

    pub fn perks(&self) -> Perks {
        self.guns.perks()
    }

    /// A gun is in hand and neither reloading nor being switched.
    pub fn ready(&self) -> bool {
        self.guns.ready()
    }

    /// How the gun in hand looks this frame.
    pub fn grip(&self) -> Grip {
        Grip {
            gun: self.guns.held().map(Gun::id),
            raised: self.sights.amount(),
            shots: self.evidence.shots,
            switch: self.guns.switch_progress(),
            reload: self.guns.reload_seconds(),
            hit: None,
            empty: self.ammo().is_some_and(|ammo| ammo.magazine == 0),
        }
    }

    pub fn armed(&self) -> bool {
        self.guns.held().is_some()
    }

    /// What the gun that fired this frame's shot does to a mission's enemies.
    pub fn mission_damage(&self) -> Option<Falloff> {
        self.spray.as_ref().map(|(_, spec)| spec.mission_damage)
    }

    pub fn ammo(&self) -> Option<Ammo> {
        self.guns.held().map(Gun::ammo)
    }

    /// The held gun's inventory key; zero for one without a source row.
    pub fn held_key(&self) -> Option<u32> {
        Some(self.guns.held()?.id().inventory_key)
    }

    /// What the latest step did, for sounds and animation.
    pub fn events(&self) -> StepEvents {
        self.events
    }

    /// The radar does not show shots of the gun in hand.
    pub fn silenced(&self) -> bool {
        let silenced = |gun: &Gun| super::original_gun::silenced(gun.id());
        self.guns.held().is_some_and(silenced)
    }

    pub fn evidence(&self) -> Evidence {
        self.evidence
    }

    pub fn impacts(&self) -> Impacts {
        self.impacts
    }

    /// Grenades left, for the display.
    #[expect(dead_code, reason = "The match display will draw it.")]
    pub fn grenades(&self) -> u32 {
        self.grenades.count()
    }

    fn throw(&mut self, held: Option<(ControlDevice, Buttons)>, dt: f32) {
        let button = held.and_then(|(device, held)| grenade_button(device, held));
        let pressed = !self.melee.swinging()
            && button.is_some_and(|button| self.presses.pressed(held, button));
        self.toss = self.grenades.step(pressed, button.is_some(), dt);
        match self.toss {
            Some(Toss::Started) => self.guns.put_away(),
            Some(Toss::Finished) => self.guns.take_out(),
            Some(Toss::Thrown { .. } | Toss::Burst) => self.evidence.grenades += 1,
            None => {}
        }
    }

    /// A melee cancels a reload and is refused during a switch or a throw.
    fn swing(&mut self, held: Option<(ControlDevice, Buttons)>, dt: f32) {
        if self.melee.step(dt) {
            self.guns.resume();
        }
        let pressed = held
            .and_then(|(device, held)| melee_button(device, held))
            .is_some_and(|button| self.presses.pressed(held, button));
        if pressed && self.armed() && !self.guns.switching() && !self.grenades.busy() {
            self.guns.put_away();
            self.melee.start();
        }
    }

    /// Whether this player's swing can land now. Call [`Self::land_melee`] when
    /// it does.
    pub fn melee_live(&self) -> bool {
        self.melee.live()
    }

    pub fn land_melee(&mut self) {
        self.melee.land();
        self.evidence.melee_hits += 1;
    }

    /// Turns a bullet from [`Self::step`] into a flying round, if the gun fires
    /// those.
    pub fn launched(&self, shot: &Shot) -> Option<Rocket> {
        let (_, spec) = self.spray?;
        Some(Rocket::new(shot, spec.flight?))
    }

    /// The grenade that left the hand in the latest [`Self::step`].
    pub fn thrown(
        &self,
        owner: usize,
        view: &View,
        context: &MissionContext,
    ) -> Result<Option<Frag>> {
        let eye = view.camera.view.eye;
        Ok(match self.toss {
            Some(Toss::Thrown { fuse }) => {
                // With the pointer off the screen it goes straight ahead.
                let aim = view.aim.unwrap_or(AimPoint::Angles([0.; 2]));
                let direction = aim.direction(&view.camera, view.aspect)?;
                // A level that cannot be read only costs the softer throw.
                let target = level_line::trace(context, eye, direction, TARGET_REACH)
                    .ok()
                    .flatten()
                    .map(|contact| contact.distance);
                Some(Frag::thrown(owner, eye, direction, target, fuse))
            }
            Some(Toss::Burst) => Some(Frag::dropped(owner, eye, 0.)),
            _ => None,
        })
    }

    /// The live grenade a dying player lets go of at `position`.
    pub fn drop_grenade(&mut self, owner: usize, position: [f32; 3]) -> Option<Frag> {
        let fuse = self.grenades.drop_live()?;
        Some(Frag::dropped(owner, position, fuse))
    }

    /// Reads one frame of buttons and returns the bullet that leaves, if any. A
    /// shotgun's pellets leave one in each frame.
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
        self.throw(held, dt);
        self.swing(held, dt);
        if switch_buttons(held).any(|button| self.presses.pressed(held, button)) {
            self.guns.switch_next();
        }
        let changes_mode = held.is_some_and(|_| self.presses.pressed(held, MODE_BUTTON));
        if changes_mode && self.guns.next_mode() {
            self.spray = None;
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
        self.note_gun();
        let Some((view, aim)) = aimed else {
            self.spray = None;
            return Ok(None);
        };
        if let (true, Some(gun)) = (fired, self.guns.held()) {
            self.evidence.shots += 1;
            let spec = *gun.spec();
            // The shot's own kick comes after it. The original's order is not
            // known.
            let spread = self
                .steadiness()
                .map_or(0., |numbers| self.accuracy.spread(&numbers));
            let spray = Spray::new(spec.pellets, spread, self.draw(shooter));
            self.spray = Some((spray, spec));
        }
        let Some((mut spray, spec)) = self.spray else {
            return Ok(None);
        };
        let direction = aim.direction(&view.camera, view.aspect)?;
        let Some(direction) = spray.next(direction, self.draw(shooter)) else {
            self.spray = None;
            return Ok(None);
        };
        self.spray = Some((spray, spec));
        Ok(Some(Shot {
            shooter,
            origin: view.camera.view.eye,
            direction,
            range: spec.range,
            damage: spec.damage,
        }))
    }

    fn draw(&mut self, shooter: usize) -> [f32; 2] {
        self.draws += 1;
        draws(shooter, self.draws)
    }

    /// Finds what a shot from [`Self::step`] met and marks it. Resolve every
    /// player's shot against the same bodies before applying any damage.
    pub fn resolve(
        &mut self,
        context: &MissionContext,
        shot: &Shot,
        bodies: &[(usize, Body)],
        boards: &[Board],
    ) -> (ShotEnd, Option<usize>) {
        let level = level_distance(context, shot.origin, shot.direction, shot.range);
        self.land_among(shot, level, bodies, boards)
    }

    /// Also returns the board the shot ended on, if it met one. A board stops
    /// a shot as the level does.
    fn land_among(
        &mut self,
        shot: &Shot,
        level: Result<Option<f32>>,
        bodies: &[(usize, Body)],
        boards: &[Board],
    ) -> (ShotEnd, Option<usize>) {
        // Without the level, a board behind a wall must not count.
        let nearest = match &level {
            Ok(limit) => nearest_board(shot, *limit, boards.iter().copied()),
            Err(_) => None,
        };
        let Some((board, distance)) = nearest else {
            return (self.land(shot, level, bodies), None);
        };
        let end = self.land(shot, Ok(Some(distance)), bodies);
        (end, matches!(end, ShotEnd::World { .. }).then_some(board))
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

/// Two random numbers from 0 to 1 for a player's nth draw (SplitMix64). They
/// are the host's own and leave the original's random sequence alone.
fn draws(shooter: usize, shot: u64) -> [f32; 2] {
    let mix = |mut x: u64| {
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    };
    let seed = mix(shooter as u64 + 1);
    let bits = mix(seed.wrapping_add(shot.wrapping_mul(0x9e37_79b9_7f4a_7c15)));
    [bits >> 40, bits & 0xff_ffff].map(|bits| bits as f32 / 0x100_0000 as f32)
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

/// Next weapon: D-pad down on the Remote and right on the others in the
/// original's presets. The Remote's 1, which is the 1 key, and a pad's top face
/// button are the host's own.
fn switch_buttons(held: Option<(ControlDevice, Buttons)>) -> impl Iterator<Item = Buttons> {
    let buttons: &[Buttons] = match held {
        Some((ControlDevice::Remote, _)) => &[Buttons::DPAD_DOWN, Buttons::ONE_X],
        Some((ControlDevice::Classic, _)) => &[Buttons::DPAD_RIGHT, Buttons::ONE_X],
        Some((ControlDevice::GameCube, _)) => &[Buttons::DPAD_RIGHT],
        None => &[],
    };
    buttons.iter().copied()
}

/// The melee button of the fresh profile's preset, if it is down. The Remote's
/// is a gesture; D-pad left, which is the F key, stands in for it.
fn melee_button(device: ControlDevice, held: Buttons) -> Option<Buttons> {
    let button = match device {
        ControlDevice::Remote => Buttons::DPAD_LEFT,
        ControlDevice::Classic => Buttons::L,
        // Read only while Z is held.
        ControlDevice::GameCube if held.contains(Buttons::ZR) => Buttons::B,
        ControlDevice::GameCube => return None,
    };
    held.contains(button).then_some(button)
}

/// The grenade button of the fresh profile's preset, if it is down.
fn grenade_button(device: ControlDevice, held: Buttons) -> Option<Buttons> {
    let button = match device {
        ControlDevice::Remote => Buttons::PLUS,
        ControlDevice::Classic => Buttons::R,
        // Read only while Z is up.
        ControlDevice::GameCube if held.contains(Buttons::ZR) => return None,
        ControlDevice::GameCube => Buttons::TWO_Y,
    };
    held.contains(button).then_some(button)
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

/// The level does not block the way between two points.
pub(super) fn clear_line(context: &MissionContext, from: [f32; 3], to: [f32; 3]) -> Result<bool> {
    let delta: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let length = delta.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length <= 0. {
        return Ok(true);
    }
    let direction = delta.map(|v| v / length);
    Ok(level_distance(context, from, direction, length)?.is_none())
}

/// Distance to the static level along a unit direction, up to `range`, from the
/// maps of `context`.
pub(super) fn level_distance(
    context: &MissionContext,
    origin: [f32; 3],
    direction: [f32; 3],
    range: f32,
) -> Result<Option<f32>> {
    let contact = level_line::trace(context, origin, direction, range)?;
    Ok(contact.map(|contact| contact.distance))
}

/// [`level_distance`] with the closed doors in the way too.
pub(super) fn barred_distance(
    context: &MissionContext,
    doors: &[Board],
    origin: [f32; 3],
    direction: [f32; 3],
    range: f32,
) -> Result<Option<f32>> {
    let level = level_distance(context, origin, direction, range)?;
    let doors = doors
        .iter()
        .filter_map(|door| door.entry(origin, direction))
        .filter(|distance| *distance <= range);
    Ok(level.into_iter().chain(doors).min_by(f32::total_cmp))
}

#[cfg(test)]
#[path = "tests/live_weapon.rs"]
mod tests;
