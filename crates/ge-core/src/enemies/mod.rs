//! The mission's enemies: noticing a player, fighting and dying.
//!
//! The two states scripts wait for, when each is sent and who starts in combat
//! follow the original, from static reading, as do health, sight, hearing, the
//! first shot's delay and damage. Suspicion, armour, cover, calling out, the
//! limit on attackers, gaining accuracy and idle animation are left out.
//! [`SOLDIER`] says which of its numbers are made up.
//! An enemy never reads the level: the caller answers lines of sight, applies
//! the returned movement and resolves the returned shots.
mod senses;
mod vitals;

use crate::{
    combat::{
        Body, Controls, Falloff, FireMode, Hit, Part, STAND_IN_PISTOL, Shot, Weapon, WeaponSpec,
        scatter,
    },
    mission::catalog::Difficulty,
};
use anyhow::{Result, ensure};
use senses::Senses;
use std::f32::consts::{PI, TAU};
pub use vitals::{Vitals, VitalsEvent};

/// The script event a [`Signal`] state arrives as, and the one for a death.
pub const STATE_EVENT: u32 = 0x10c;
pub const DEATH_EVENT: u32 = 0x103;

/// Time in combat after which [`Signal::Fighting`] is sent without a shot.
const FIGHTING_SECONDS: f32 = 3.5;

/// An enemy who is hit rouses others this close.
pub const ROUSE_DISTANCE: f32 = 4.;
/// How far a shot is heard: the P99's, used for every gun.
pub const SHOT_LOUDNESS: f32 = 34.;

/// Arms and legs, which this share of the damage is inferred to be for.
const LIMB_DAMAGE: f32 = 0.6;

/// Damage to an enemy as a fraction of its health. `gun` is the weapon's
/// single-player damage. A head hit within the gun's far distance kills.
pub fn damage(hit: &Hit, gun: &Falloff, difficulty: Difficulty) -> f32 {
    let part = match hit.part {
        Part::Head if hit.distance < gun.far_distance => return 1.,
        Part::Head | Part::Torso => 1.,
        Part::Limb => LIMB_DAMAGE,
    };
    // The order of the four is inferred.
    let level = match difficulty {
        Difficulty::Operative => 1.4,
        Difficulty::Agent => 1.2,
        Difficulty::DoubleOSeven | Difficulty::Classic => 1.,
    };
    gun.at(hit.distance) * part * level
}

/// What the level multiplies an enemy's damage to a player by.
pub fn damage_to_player(difficulty: Difficulty) -> f32 {
    match difficulty {
        Difficulty::Operative => 0.25,
        Difficulty::Agent => 0.35,
        Difficulty::DoubleOSeven => 0.5,
        Difficulty::Classic => 0.2,
    }
}

/// What an enemy tells its trigger's script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// A player has just come into sight.
    SawPlayer,
    /// Once per enemy: it has been in combat for a while, or has fired.
    Fighting,
    Died,
}

impl Signal {
    /// The script event and, for a state, its token.
    pub const fn event(self) -> (u32, Option<u32>) {
        match self {
            Self::SawPlayer => (STATE_EVENT, Some(0x5210_0002)),
            Self::Fighting => (STATE_EVENT, Some(0x5210_0006)),
            Self::Died => (DEATH_EVENT, None),
        }
    }
}

/// How alert an enemy is. The original has a suspicious mood between these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Calm,
    Combat,
}

/// What one mood can see. Angles are half of the view's, in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sight {
    pub range: f32,
    pub sideways: f32,
    pub upward: f32,
    /// Added to the two angles for a player closer than [`CLOSE`].
    pub close: [f32; 2],
}

const CLOSE: f32 = 4.;
/// One degree in radians.
const DEGREE: f32 = PI / 180.;

/// Numbers of one kind of enemy. Angles are in radians.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Traits {
    pub calm: Sight,
    pub combat: Sight,
    pub eye_height: f32,
    pub turn_speed: f32,
    pub walk_speed: f32,
    /// A walking enemy with a clear line comes no closer than this.
    pub keep_distance: f32,
    /// Time a player must be in sight before a shot.
    pub reaction_seconds: f32,
    /// Shots in a row, and the rest after them.
    pub volley: u32,
    pub rest_seconds: f32,
    /// Widest angle of a shot from the player's chest.
    pub aim_error: f32,
    pub weapon: WeaponSpec,
}

/// The Tutorial's enemies with the AK-47. Sight, reaction time, damage and the
/// time between shots follow the original, though that time and the widening
/// in combat are inferred. The rest is authored.
pub const SOLDIER: Traits = Traits {
    calm: Sight {
        range: 14.,
        sideways: 45. * DEGREE,
        upward: 30. * DEGREE,
        close: [45. * DEGREE, 20. * DEGREE],
    },
    // The original's 50 units, cut to the gun's reach.
    combat: Sight {
        range: 28.,
        sideways: 80. * DEGREE,
        upward: 60. * DEGREE,
        close: [45. * DEGREE, 20. * DEGREE],
    },
    eye_height: 1.52,
    turn_speed: 4.,
    walk_speed: 2.,
    keep_distance: 6.,
    reaction_seconds: 0.2,
    volley: 5,
    rest_seconds: 1.5,
    aim_error: 0.08,
    weapon: WeaponSpec {
        damage: Falloff {
            near: 0.075,
            near_distance: 11.5,
            far_distance: 28.,
            far: 0.02,
        },
        magazine: 30,
        reserve: 30,
        shot_interval: 0.1,
        mode: FireMode::Automatic,
        ..STAND_IN_PISTOL
    },
};

/// How an enemy enters the level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entrance {
    pub position: [f32; 3],
    /// Radians; zero faces +Z.
    pub yaw: f32,
    pub role: Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Stands calmly where it was placed and stays there in combat.
    Guard,
    /// Starts in combat, always knows where the players are and walks to them.
    Attacker,
}

/// A living player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub slot: usize,
    pub body: Body,
}

/// What happens around an enemy in one frame.
pub struct Surroundings<'a> {
    pub targets: &'a [Target],
    /// Whether nothing of the level is between two points. It is asked for
    /// each enemy a few times per second.
    pub clear: &'a mut dyn FnMut([f32; 3], [f32; 3]) -> bool,
    /// Random numbers from 0 to 1.
    pub draw: &'a mut dyn FnMut() -> f32,
}

/// What an enemy wants done after one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    /// Metres to walk this frame along X and Z.
    pub walk: [f32; 2],
    pub shot: Option<Shot>,
    pub signals: Vec<Signal>,
}

/// The point of a body that eyes and guns look for.
fn chest(body: &Body) -> [f32; 3] {
    let [x, y, z] = body.feet;
    [x, y + body.height * 0.7, z]
}

/// An angle within half a turn of zero.
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

#[derive(Debug, Clone)]
pub struct Enemy {
    traits: Traits,
    role: Role,
    position: [f32; 3],
    yaw: f32,
    pitch: f32,
    mood: Mood,
    health: f32,
    dead_seconds: Option<f32>,
    senses: Senses,
    weapon: Weapon,
    combat_seconds: f32,
    fighting_sent: bool,
    shots: u32,
    reload_seconds: Option<f32>,
    hit_seconds: Option<f32>,
    /// Shots left in this volley, and the wait before the next one.
    volley: u32,
    rest: f32,
    /// The player a hit or a noise points to, until the next step.
    roused_by: Option<usize>,
}

impl Enemy {
    pub fn new(entrance: Entrance, traits: Traits) -> Result<Self> {
        ensure!(
            entrance
                .position
                .iter()
                .chain([&entrance.yaw])
                .all(|n| n.is_finite()),
            "enemy placement is not finite"
        );
        ensure!(
            [
                traits.calm.range,
                traits.combat.range,
                traits.eye_height,
                traits.turn_speed,
                traits.walk_speed,
                traits.keep_distance,
                traits.reaction_seconds,
                traits.rest_seconds,
                traits.aim_error,
            ]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.)
                && traits.volley > 0,
            "enemy numbers are out of range"
        );
        Ok(Self {
            traits,
            role: entrance.role,
            position: entrance.position,
            yaw: wrap(entrance.yaw),
            pitch: 0.,
            mood: match entrance.role {
                Role::Guard => Mood::Calm,
                Role::Attacker => Mood::Combat,
            },
            health: 1.,
            dead_seconds: None,
            senses: Senses::default(),
            weapon: Weapon::new(traits.weapon)?,
            combat_seconds: 0.,
            fighting_sent: false,
            shots: 0,
            reload_seconds: None,
            hit_seconds: None,
            volley: traits.volley,
            rest: 0.,
            roused_by: None,
        })
    }

    pub fn position(&self) -> [f32; 3] {
        self.position
    }

    /// The caller moves an enemy, after the level has had its say.
    pub fn set_position(&mut self, position: [f32; 3]) {
        if position.iter().all(|n| n.is_finite()) {
            self.position = position;
        }
    }

    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    /// Where it aims up or down, in radians; positive is up.
    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    pub fn mood(&self) -> Mood {
        self.mood
    }

    /// Fraction of full health, 0 to 1.
    pub fn health(&self) -> f32 {
        self.health
    }

    pub fn alive(&self) -> bool {
        self.dead_seconds.is_none()
    }

    /// Time since it died.
    pub fn dead_seconds(&self) -> Option<f32> {
        self.dead_seconds
    }

    /// Shots fired so far.
    pub fn shots(&self) -> u32 {
        self.shots
    }

    /// Time since the running reload began.
    pub fn reload_seconds(&self) -> Option<f32> {
        self.reload_seconds
    }

    /// Time since it was last hit.
    pub fn hit_seconds(&self) -> Option<f32> {
        self.hit_seconds
    }

    /// What shots can hit; `None` once dead.
    pub fn body(&self) -> Option<Body> {
        self.alive().then(|| Body::player(self.position, 0.))
    }

    fn eye(&self) -> [f32; 3] {
        let [x, y, z] = self.position;
        [x, y + self.traits.eye_height, z]
    }

    /// A noise or a comrade's hit, `reach` metres loud, that gives away the
    /// player in `slot`. The original reaches suspicion first.
    pub fn rouse(&mut self, from: [f32; 3], reach: f32, slot: usize) {
        if self.alive() && senses::apart(self.position, from) <= reach {
            self.roused_by = Some(slot);
        }
    }

    /// Takes damage from the player in `attacker`, as a share of full health.
    /// Returns [`Signal::Died`] for the hit that kills.
    pub fn hurt(&mut self, amount: f32, attacker: usize) -> Option<Signal> {
        if !self.alive() || !amount.is_finite() || amount <= 0. {
            return None;
        }
        self.health = (self.health - amount).max(0.);
        self.roused_by = Some(attacker);
        self.hit_seconds = Some(0.);
        if self.health > 0. {
            return None;
        }
        self.dead_seconds = Some(0.);
        self.reload_seconds = None;
        Some(Signal::Died)
    }

    pub fn step(&mut self, seconds: f32, around: &mut Surroundings<'_>) -> Step {
        let seconds = if seconds.is_finite() {
            seconds.max(0.)
        } else {
            0.
        };
        let mut step = Step::default();
        for time in [&mut self.hit_seconds, &mut self.reload_seconds] {
            *time = time.map(|time| time + seconds);
        }
        if let Some(dead) = &mut self.dead_seconds {
            *dead += seconds;
            return step;
        }
        let looked = self.senses.look(
            self.eye(),
            self.yaw,
            match self.mood {
                Mood::Calm => self.traits.calm,
                Mood::Combat => self.traits.combat,
            },
            seconds,
            around,
        );
        if looked.noticed {
            step.signals.push(Signal::SawPlayer);
            self.mood = Mood::Combat;
        }
        if let Some(attacker) = self.roused_by.take() {
            self.mood = Mood::Combat;
            if looked.target.is_none() {
                self.senses.learn(attacker, around.targets);
            }
        }
        if self.role == Role::Attacker && looked.target.is_none() {
            self.senses.learn_nearest(self.position, around.targets);
        }
        if self.mood == Mood::Calm {
            return step;
        }
        self.combat_seconds += seconds;
        if !self.fighting_sent && self.combat_seconds >= FIGHTING_SECONDS {
            self.fighting_sent = true;
            step.signals.push(Signal::Fighting);
        }
        // Sight is checked a few times per second; the aim follows every frame.
        let goal = looked
            .target
            .map(|target| chest(&target.body))
            .or(self.senses.known());
        let Some(goal) = goal else {
            return step;
        };
        let facing = self.turn(goal, seconds);
        if self.role == Role::Attacker {
            step.walk = self.walk(goal, looked.target.is_some(), seconds);
        }
        let fires = self.trigger(seconds, looked.target.is_some() && facing);
        if fires {
            self.shots = self.shots.wrapping_add(1);
            // Sent on the update after the shot.
            self.combat_seconds = self.combat_seconds.max(FIGHTING_SECONDS);
            step.shot = Some(self.shoot(goal, around.draw));
        }
        step
    }

    /// Turns towards a point and returns whether it now faces it.
    fn turn(&mut self, goal: [f32; 3], seconds: f32) -> bool {
        let eye = self.eye();
        let [x, y, z] = std::array::from_fn(|i| goal[i] - eye[i]);
        let flat: f32 = f32::hypot(x, z);
        if flat < 1e-3 {
            return true;
        }
        self.pitch = f32::atan2(y, flat);
        let most = self.traits.turn_speed * seconds;
        let off = wrap(f32::atan2(x, z) - self.yaw);
        self.yaw = wrap(self.yaw + off.clamp(-most, most));
        off.abs() <= most.max(0.05)
    }

    fn walk(&self, goal: [f32; 3], sees: bool, seconds: f32) -> [f32; 2] {
        let way = [goal[0] - self.position[0], goal[2] - self.position[2]];
        let distance = way[0].hypot(way[1]);
        // Out of sight it walks up to the place itself.
        let left = distance - if sees { self.traits.keep_distance } else { 0.5 };
        if left <= 0. {
            return [0.; 2];
        }
        let length = (self.traits.walk_speed * seconds).min(left);
        way.map(|part| part / distance * length)
    }

    /// Advances the gun and returns whether it fires.
    fn trigger(&mut self, seconds: f32, ready: bool) -> bool {
        self.rest = (self.rest - seconds).max(0.);
        let pull =
            ready && self.rest == 0. && self.senses.seen_seconds() >= self.traits.reaction_seconds;
        let events = self.weapon.step(
            Controls {
                fire_held: pull,
                ..Controls::default()
            },
            seconds,
        );
        if events.reload_started {
            self.reload_seconds = Some(0.);
        } else if events.reload_finished {
            self.reload_seconds = None;
        }
        if events.fired {
            self.volley -= 1;
            if self.volley == 0 {
                self.volley = self.traits.volley;
                self.rest = self.traits.rest_seconds;
            }
            // Enemies reload but never run out.
            self.weapon.add_reserve(1);
        }
        events.fired
    }

    fn shoot(&self, goal: [f32; 3], draw: &mut dyn FnMut() -> f32) -> Shot {
        let origin = self.eye();
        let way: [f32; 3] = std::array::from_fn(|i| goal[i] - origin[i]);
        let length = way.iter().map(|part| part * part).sum::<f32>().sqrt();
        let direction = if length > 1e-3 {
            way.map(|part| part / length)
        } else {
            [self.yaw.sin(), 0., self.yaw.cos()]
        };
        Shot {
            // Players are numbered from zero, so this is none of them.
            shooter: usize::MAX,
            origin,
            direction: scatter(direction, self.traits.aim_error, [draw(), draw()]),
            range: self.traits.weapon.range,
            damage: self.traits.weapon.damage,
        }
    }
}

#[cfg(test)]
mod tests;
