//! One held weapon: trigger, magazine and reload timing.
use anyhow::{Result, ensure};
use serde::Serialize;

use super::{Flight, Pellets, Perks, Steadiness};

/// Damage by distance, as fractions of full health: flat up to the near
/// distance, linear to the far one and flat beyond.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Falloff {
    pub near: f32,
    pub near_distance: f32,
    pub far_distance: f32,
    pub far: f32,
}

impl Falloff {
    pub const fn flat(damage: f32) -> Self {
        Self {
            near: damage,
            near_distance: 0.,
            far_distance: 0.,
            far: damage,
        }
    }

    pub fn at(&self, distance: f32) -> f32 {
        if distance <= self.near_distance {
            self.near
        } else if distance >= self.far_distance {
            self.far
        } else {
            let along = (distance - self.near_distance) / (self.far_distance - self.near_distance);
            self.near + (self.far - self.near) * along
        }
    }
}

/// What one trigger pull does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FireMode {
    /// One round per pull.
    Semi,
    /// Keeps firing while the trigger is held.
    Automatic,
    /// This many rounds per pull, even if the trigger is let go.
    Burst(u32),
}

/// Weapon numbers. Times are in seconds, distances in world units.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WeaponSpec {
    pub damage: Falloff,
    /// Damage to a mission's enemies, as fractions of their health.
    pub mission_damage: Falloff,
    pub magazine: u32,
    /// Rounds carried besides the full magazine.
    pub reserve: u32,
    pub pellets: Pellets,
    /// Set for rounds that fly and explode.
    pub flight: Option<Flight>,
    /// Shortest time between two shots.
    pub shot_interval: f32,
    pub handling: Handling,
    pub range: f32,
    pub mode: FireMode,
    /// View angle while aiming, top to bottom, in degrees.
    pub aimed_view: f32,
    pub hip: Steadiness,
    pub aimed: Steadiness,
    /// Times the still and moving accuracy of a crouched player.
    pub crouched_accuracy: f32,
}

/// How long the arms take, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Handling {
    /// From the start of a reload until the rounds are in the magazine.
    pub load: f32,
    /// From the start of a reload until the gun can fire.
    pub reload: f32,
    /// Putting the gun away.
    pub lower: f32,
    /// Taking the gun out until it can fire.
    pub raise: f32,
    /// Set for a gun that loads one round at a time; it replaces `load` and
    /// `reload`.
    pub shells: Option<Shells>,
}

/// The parts of loading one round at a time, in seconds. Pulling the trigger
/// after the first round goes straight to the finish.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Shells {
    /// Until the hand reaches for the first round.
    pub start: f32,
    /// From reaching for a round until it is in the magazine.
    pub load: f32,
    /// From reaching for a round until reaching for the next.
    pub next: f32,
    /// From the last round until the gun can fire.
    pub finish: f32,
}

/// Seconds of summed frame times that may be missing when a wait ends.
const ROUNDING: f32 = 1e-4;

/// A made-up pistol, not the original's numbers.
pub const STAND_IN_PISTOL: WeaponSpec = WeaponSpec {
    damage: Falloff::flat(0.25),
    mission_damage: Falloff::flat(0.25),
    magazine: 7,
    reserve: 70,
    pellets: Pellets::ONE,
    flight: None,
    shot_interval: 0.2,
    handling: Handling {
        load: 1.,
        reload: 1.5,
        lower: 0.25,
        raise: 0.25,
        shells: None,
    },
    range: 200.,
    mode: FireMode::Semi,
    aimed_view: 35.,
    hip: STAND_IN_STEADINESS,
    aimed: Steadiness {
        still: 1.,
        moving: 0.9,
        ..STAND_IN_STEADINESS
    },
    crouched_accuracy: 1.05,
};

/// Authored, like the pistol.
pub const STAND_IN_STEADINESS: Steadiness = Steadiness {
    still: 0.9,
    moving: 0.7,
    kick: 0.5,
    recovery_seconds: 0.8,
    settle_seconds: 0.6,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Ammo {
    pub magazine: u32,
    pub reserve: u32,
}

impl Ammo {
    pub const fn total(self) -> u32 {
        self.magazine.saturating_add(self.reserve)
    }
}

/// One frame of the owner's buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Controls {
    pub fire_pressed: bool,
    pub fire_held: bool,
    pub reload_pressed: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct StepEvents {
    pub fired: bool,
    /// The trigger was pulled with no round left to load.
    pub dry: bool,
    pub reload_started: bool,
    pub reload_finished: bool,
}

/// A running reload.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reload {
    part: Part,
    /// Seconds into the part.
    elapsed: f32,
    /// The part's rounds are in the magazine.
    loaded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// A whole magazine.
    Magazine,
    ShellStart,
    Shell {
        first: bool,
    },
    ShellFinish,
}

impl Reload {
    fn new(part: Part) -> Self {
        Self {
            part,
            elapsed: 0.,
            loaded: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weapon {
    /// The gun's own numbers, before its owner's perks.
    base: WeaponSpec,
    spec: WeaponSpec,
    ammo: Ammo,
    cooldown: f32,
    reload: Option<Reload>,
    /// Rounds still owed by a running burst.
    burst: u32,
}

impl Weapon {
    /// A loaded weapon.
    pub fn new(spec: WeaponSpec) -> Result<Self> {
        ensure!(
            [
                spec.damage.near,
                spec.damage.near_distance,
                spec.damage.far_distance,
                spec.damage.far,
                spec.shot_interval,
                spec.handling.load,
                spec.handling.reload,
                spec.handling.lower,
                spec.handling.raise,
                spec.range,
                spec.pellets.cone,
                spec.crouched_accuracy
            ]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.),
            "weapon numbers must be finite and not negative"
        );
        ensure!(
            spec.aimed_view > 0. && spec.aimed_view < 180.,
            "weapon aimed view is not an angle"
        );
        ensure!(
            spec.handling.shells.is_none_or(|times| {
                [times.start, times.load, times.next, times.finish]
                    .iter()
                    .all(|value| value.is_finite() && *value >= 0.)
            }),
            "weapon shell times must be finite and not negative"
        );
        ensure!(
            spec.hip.usable() && spec.aimed.usable(),
            "weapon accuracy numbers must be finite and not negative"
        );
        ensure!(
            spec.flight.is_none_or(|flight| {
                [flight.speed, flight.drop, flight.life]
                    .iter()
                    .all(|value| value.is_finite() && *value >= 0.)
            }),
            "weapon flight numbers must be finite and not negative"
        );
        ensure!(spec.pellets.count > 0, "weapon round holds no pellets");
        ensure!(spec.magazine > 0, "weapon magazine holds no rounds");
        ensure!(
            spec.mode != FireMode::Burst(0),
            "weapon burst holds no rounds"
        );
        Ok(Self {
            base: spec,
            spec,
            ammo: Ammo {
                magazine: spec.magazine,
                reserve: spec.reserve,
            },
            cooldown: 0.,
            reload: None,
            burst: 0,
        })
    }

    pub fn spec(&self) -> &WeaponSpec {
        &self.spec
    }

    pub fn ammo(&self) -> Ammo {
        self.ammo
    }

    /// Replaces the ammunition, up to what the weapon holds.
    pub fn set_ammo(&mut self, ammo: Ammo) {
        self.ammo = Ammo {
            magazine: ammo.magazine.min(self.spec.magazine),
            reserve: ammo.reserve.min(self.spec.reserve),
        };
    }

    /// Adds to the reserve, up to its limit, and returns the rounds taken.
    pub fn add_reserve(&mut self, rounds: u32) -> u32 {
        let taken = rounds.min(self.spec.reserve.saturating_sub(self.ammo.reserve));
        self.ammo.reserve += taken;
        taken
    }

    /// Gives the weapon to a player with `perks`. Rounds a smaller magazine
    /// cannot hold go to the reserve.
    pub(super) fn fit(&mut self, perks: Perks) {
        self.spec = WeaponSpec {
            mode: self.spec.mode,
            ..perks.fitted(self.base)
        };
        let over = self.ammo.magazine.saturating_sub(self.spec.magazine);
        self.ammo.magazine -= over;
        self.add_reserve(over);
    }

    /// Fills the magazine if it held as much as the weapon's own numbers allow.
    pub(super) fn top_up(&mut self) {
        if self.ammo.magazine >= self.base.magazine {
            self.ammo.magazine = self.spec.magazine;
        }
    }

    /// Puts the weapon away. An unfinished reload or burst is lost, but rounds
    /// already loaded stay.
    pub fn stow(&mut self) {
        self.reload = None;
        self.burst = 0;
    }

    /// A shot is not over, so nothing may change about the weapon.
    pub(super) fn firing(&self) -> bool {
        self.burst > 0 || self.cooldown > ROUNDING
    }

    pub(super) fn set_mode(&mut self, mode: FireMode) {
        self.spec.mode = mode;
    }

    /// Seconds into the reload's animation, which a perk can speed up. A gun
    /// that loads one round at a time stays past the start while it does.
    pub fn reload_seconds(&self) -> Option<f32> {
        let reload = self.reload?;
        let before = match (reload.part, self.spec.handling.shells) {
            (Part::Shell { .. } | Part::ShellFinish, Some(times)) => times.start,
            _ => 0.,
        };
        let speed = if self.spec.handling.reload > 0. {
            self.base.handling.reload / self.spec.handling.reload
        } else {
            1.
        };
        Some((before + reload.elapsed) * speed)
    }

    pub fn reloading(&self) -> bool {
        self.reload.is_some()
    }

    /// Advances one frame. At most one shot leaves per frame. An empty magazine
    /// reloads by itself once the last shot is over; firing never interrupts a
    /// reload.
    pub fn step(&mut self, controls: Controls, dt: f32) -> StepEvents {
        let mut events = StepEvents::default();
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        // The part of a frame past the end of the wait counts toward the next.
        self.cooldown = (self.cooldown - dt).max(-dt);
        if let Some(reload) = self.reload {
            self.reload = self.step_reload(reload, controls.fire_pressed, dt);
            if self.reload.is_some() {
                return events;
            }
            events.reload_finished = true;
        }
        let held = self.spec.mode == FireMode::Automatic && controls.fire_held;
        let trigger = controls.fire_pressed || held || self.burst > 0;
        if trigger && self.ammo.magazine > 0 {
            if self.cooldown <= ROUNDING {
                self.ammo.magazine -= 1;
                let carried = if controls.fire_pressed {
                    0.
                } else {
                    self.cooldown.min(0.)
                };
                self.cooldown = self.spec.shot_interval + carried;
                self.burst = match self.spec.mode {
                    // The magazine running out ends a burst.
                    _ if self.ammo.magazine == 0 => 0,
                    FireMode::Burst(rounds) if self.burst == 0 => rounds - 1,
                    _ => self.burst.saturating_sub(1),
                };
                events.fired = true;
            }
            return events;
        }
        // The original starts this reload from an event late in the shot's
        // animation; here it waits for the time between two shots.
        let empty = self.ammo.magazine == 0 && self.cooldown <= ROUNDING;
        if (controls.reload_pressed || empty)
            && self.ammo.magazine < self.spec.magazine
            && self.ammo.reserve > 0
        {
            self.reload = Some(Reload::new(match self.spec.handling.shells {
                Some(_) => Part::ShellStart,
                None => Part::Magazine,
            }));
            self.burst = 0;
            events.reload_started = true;
        } else if trigger && self.ammo.total() == 0 {
            events.dry = true;
        }
        events
    }

    /// The seconds until the part's rounds are in, and until it ends.
    fn part_times(&self, part: Part) -> (f32, f32) {
        let handling = self.spec.handling;
        match (part, handling.shells) {
            (Part::ShellStart, Some(times)) => (f32::INFINITY, times.start),
            (Part::Shell { .. }, Some(times)) => (times.load, times.next),
            (Part::ShellFinish, Some(times)) => (f32::INFINITY, times.finish),
            _ => (handling.load, handling.reload),
        }
    }

    /// The reload after one frame, or `None` once the gun can fire.
    fn step_reload(&mut self, mut reload: Reload, stop: bool, dt: f32) -> Option<Reload> {
        let (load, end) = self.part_times(reload.part);
        reload.elapsed += dt;
        let over = reload.elapsed + ROUNDING >= end;
        let shell = matches!(reload.part, Part::Shell { .. });
        if !reload.loaded && load.is_finite() && (over || reload.elapsed + ROUNDING >= load) {
            let most = if shell { 1 } else { u32::MAX };
            let room = self.spec.magazine - self.ammo.magazine;
            let moved = room.min(self.ammo.reserve).min(most);
            self.ammo.magazine += moved;
            self.ammo.reserve -= moved;
            reload.loaded = true;
        }
        let first = matches!(reload.part, Part::Shell { first: true });
        if stop && shell && (reload.loaded || !first) {
            return Some(Reload::new(Part::ShellFinish));
        }
        if !over {
            return Some(reload);
        }
        let more = self.ammo.magazine < self.spec.magazine && self.ammo.reserve > 0;
        let part = match reload.part {
            Part::Magazine | Part::ShellFinish => return None,
            Part::ShellStart => Part::Shell { first: true },
            Part::Shell { .. } if more => Part::Shell { first: false },
            Part::Shell { .. } => Part::ShellFinish,
        };
        Some(Reload {
            elapsed: reload.elapsed - end,
            ..Reload::new(part)
        })
    }
}
