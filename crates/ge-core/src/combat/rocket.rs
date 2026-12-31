//! Rounds that fly and explode on the first thing they touch.
use super::{Body, Contact, Falloff, Hit, Shot, ShotEnd, resolve_shot};
use anyhow::Result;
use serde::Serialize;

/// Distance from the blast to the surface that set it off, so that the surface
/// does not shield the players in front of it. Authored.
const CLEARANCE: f32 = 0.05;

/// How a round flies. An ordinary bullet lands at once and has none of this.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Flight {
    /// Units per second.
    pub speed: f32,
    /// Units per second squared, downward.
    pub drop: f32,
    /// After this many seconds it is gone, without a blast.
    pub life: f32,
}

/// A round in the air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rocket {
    pub owner: usize,
    pub position: [f32; 3],
    velocity: [f32; 3],
    flight: Flight,
    damage: Falloff,
    age: f32,
    travelled: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RocketStep {
    Flying,
    /// Too old.
    Gone,
    /// It goes off at its position. A player it touched is hit besides.
    Burst(Option<Hit>),
}

impl Rocket {
    pub fn new(shot: &Shot, flight: Flight) -> Self {
        Self {
            owner: shot.shooter,
            position: shot.origin,
            velocity: shot.direction.map(|v| v * flight.speed),
            flight,
            damage: shot.damage,
            age: 0.,
            travelled: 0.,
        }
    }

    /// Advances one frame. `trace` finds the level along a line of the given
    /// unit direction and length.
    pub fn step(
        &mut self,
        dt: f32,
        bodies: &[(usize, Body)],
        mut trace: impl FnMut([f32; 3], [f32; 3], f32) -> Result<Option<Contact>>,
    ) -> Result<RocketStep> {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        self.age += dt;
        if self.age >= self.flight.life {
            return Ok(RocketStep::Gone);
        }
        self.velocity[1] -= self.flight.drop * dt;
        let speed = self.velocity.iter().map(|v| v * v).sum::<f32>().sqrt();
        let range = speed * dt;
        if range <= 0. {
            return Ok(RocketStep::Flying);
        }
        let direction = self.velocity.map(|v| v / speed);
        let world = trace(self.position, direction, range)?.map(|contact| contact.distance);
        let part = Shot {
            shooter: self.owner,
            origin: self.position,
            direction,
            range,
            damage: Falloff::flat(self.damage.at(self.travelled)),
        };
        let (step, distance) = match resolve_shot(&part, world, bodies) {
            ShotEnd::Miss => (RocketStep::Flying, range),
            ShotEnd::World { distance, .. } => (RocketStep::Burst(None), distance - CLEARANCE),
            ShotEnd::Player(hit) => (RocketStep::Burst(Some(hit)), hit.distance),
        };
        let distance = distance.max(0.);
        self.position = std::array::from_fn(|i| self.position[i] + direction[i] * distance);
        self.travelled += distance;
        Ok(step)
    }
}
