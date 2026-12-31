//! Grenades in the live mission: thrown ones, their blasts and the damage.
use anyhow::Result;
use ge_core::{
    combat::{
        Body, Cause, Contact, FRAG_FULL, Frag, ROCKET_FULL, Rocket, RocketStep, blast_damage,
    },
    versus::Damage,
};

use ge_render::figure::Block;

/// How long a blast stays on screen. Authored.
const BLAST_SECONDS: f32 = 0.5;
/// Grenades and blasts drawn at once. More still fly and hurt.
const MAX_DRAWN: usize = 8;
/// Cover is tested from a little above the blast to this height on the player.
const COVER_LIFT: f32 = 0.25;
const COVER_HEIGHT: f32 = 1.;
/// A player this close sideways, and level with the blast or a little below it,
/// is hurt even behind cover.
const NO_COVER_ASIDE: f32 = 1.;
const NO_COVER_BELOW: f32 = 2.;

/// A grenade or a blast to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Drawn {
    pub position: [f32; 3],
    /// How far through its time a blast is, from 0 to 1. `None` before it.
    pub blast: Option<f32>,
}

pub(crate) type AllDrawn = [Option<Drawn>; MAX_DRAWN];

/// Stand-in looks: a small dark cube, and a burst of cubes for a blast.
pub(crate) fn blocks(all: &AllDrawn) -> Vec<Block> {
    let mut out = Vec::new();
    for Drawn { position, blast } in all.iter().flatten() {
        let Some(progress) = blast else {
            out.push(Block {
                center: *position,
                size: 0.12,
                color: [0.1, 0.14, 0.08],
            });
            continue;
        };
        // Fast at first, and out to where the blast stops killing.
        let reach = 3. * (1. - (1. - progress).powi(2));
        let color = [1., 0.75 - 0.5 * progress, 0.3 - 0.25 * progress];
        out.extend(PIECES.iter().map(|direction| Block {
            center: std::array::from_fn(|i| position[i] + direction[i] * reach),
            size: 0.6 * (1. - progress),
            color,
        }));
    }
    out
}

/// Directions of a blast's pieces: a cube's faces and corners.
const PIECES: [[f32; 3]; 14] = {
    const C: f32 = 0.577;
    [
        [1., 0., 0.],
        [-1., 0., 0.],
        [0., 1., 0.],
        [0., -1., 0.],
        [0., 0., 1.],
        [0., 0., -1.],
        [C, C, C],
        [C, C, -C],
        [C, -C, C],
        [C, -C, -C],
        [-C, C, C],
        [-C, C, -C],
        [-C, -C, C],
        [-C, -C, -C],
    ]
};

#[derive(Default)]
pub(super) struct LiveGrenades {
    flying: Vec<Frag>,
    rockets: Vec<Rocket>,
    /// Where, and seconds since.
    blasts: Vec<([f32; 3], f32)>,
    query_failed: bool,
}

impl LiveGrenades {
    pub fn add(&mut self, frag: Frag) {
        self.flying.push(frag);
    }

    pub fn launch(&mut self, rocket: Rocket) {
        self.rockets.push(rocket);
    }

    pub fn drawn(&self) -> AllDrawn {
        let frags = self.flying.iter().map(|frag| frag.position);
        let rockets = self.rockets.iter().map(|rocket| rocket.position);
        let flying = frags.chain(rockets).map(|position| Drawn {
            position,
            blast: None,
        });
        let blasts = self.blasts.iter().map(|(position, age)| Drawn {
            position: *position,
            blast: Some(age / BLAST_SECONDS),
        });
        let mut all = blasts.chain(flying);
        std::array::from_fn(|_| all.next())
    }

    /// Advances one frame and returns the damage done in it. `bodies`
    /// has each player who can be hurt.
    pub fn step(
        &mut self,
        dt: f32,
        bodies: &[(usize, Body)],
        trace: impl Fn([f32; 3], [f32; 3], f32) -> Result<Option<Contact>>,
    ) -> Vec<Damage> {
        let failed = std::cell::Cell::new(false);
        // Without an answer from the level, the line is clear.
        let trace = |origin, direction, length| {
            trace(origin, direction, length).unwrap_or_else(|error| {
                if !self.query_failed && !failed.replace(true) {
                    eprintln!("A grenade could not be tested against the level: {error:#}");
                }
                None
            })
        };
        for (_, age) in &mut self.blasts {
            *age += dt;
        }
        self.blasts.retain(|(_, age)| *age < BLAST_SECONDS);
        let mut damage = Vec::new();
        let blasts = &mut self.blasts;
        let mut blast = |owner, position, full| {
            blasts.push((position, 0.));
            bodies
                .iter()
                .filter_map(|(victim, body)| {
                    let amount = hurt(position, full, body.feet, &trace);
                    (amount > 0.).then_some(Damage {
                        attacker: Some(owner),
                        victim: *victim,
                        amount,
                        cause: Cause::Explosion,
                    })
                })
                .collect::<Vec<_>>()
        };
        self.flying.retain_mut(|frag| {
            // The query above never fails.
            let burst = frag
                .step(dt, |origin, direction, length| {
                    Ok(trace(origin, direction, length))
                })
                .unwrap_or(true);
            if burst {
                damage.extend(blast(frag.owner, frag.position, FRAG_FULL));
            }
            !burst
        });
        self.rockets.retain_mut(|rocket| {
            let step = rocket
                .step(dt, bodies, |origin, direction, length| {
                    Ok(trace(origin, direction, length))
                })
                .unwrap_or(RocketStep::Gone);
            if let RocketStep::Burst(direct) = step {
                damage.extend(direct.map(|hit| Damage {
                    attacker: Some(hit.shooter),
                    victim: hit.target,
                    amount: hit.damage,
                    cause: Cause::Explosion,
                }));
                damage.extend(blast(rocket.owner, rocket.position, ROCKET_FULL));
            }
            step == RocketStep::Flying
        });
        self.query_failed |= failed.get();
        damage
    }
}

/// Damage of a blast to a player standing at `feet`.
fn hurt(
    blast: [f32; 3],
    full: f32,
    feet: [f32; 3],
    trace: &impl Fn([f32; 3], [f32; 3], f32) -> Option<Contact>,
) -> f32 {
    let away: [f32; 3] = std::array::from_fn(|i| feet[i] - blast[i]);
    let amount = blast_damage(length(away), full);
    let below = -away[1];
    if amount <= 0.
        || (away[0].hypot(away[2]) < NO_COVER_ASIDE && (0. ..=NO_COVER_BELOW).contains(&below))
    {
        return amount;
    }
    let mut from = blast;
    if trace(blast, [0., 1., 0.], COVER_LIFT).is_none() {
        from[1] += COVER_LIFT;
    }
    let to = [feet[0], feet[1] + COVER_HEIGHT, feet[2]];
    let line: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let distance = length(line);
    if distance > 0. && trace(from, line.map(|v| v / distance), distance).is_some() {
        return 0.;
    }
    amount
}

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|v| v * v).sum::<f32>().sqrt()
}

#[cfg(test)]
#[path = "tests/live_grenades.rs"]
mod tests;
