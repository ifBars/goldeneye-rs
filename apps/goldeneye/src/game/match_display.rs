//! Feeds each local player's `ge_core::hud::player::Display` from the live
//! mission, after the frame's shots and match rules.
use super::split::{MAX_PLAYERS, PlayerPose, PlayerView};
use anyhow::Result;
use ge_core::{
    combat::{Body, Falloff, Shot, ShotEnd, resolve_shot},
    hud::player::{Contact, Display, Frame, Kill, LastShot},
    versus,
};
use serde::Serialize;
use std::time::Instant;

/// Farthest enemy that turns the reticle red.
const RED_RANGE: f32 = 25.;
/// Time between two lines cast at the same enemy: they cost more here than in
/// the original.
const LOOK_SECONDS: f32 = 0.1;

pub(super) trait Wall: Fn([f32; 3], [f32; 3], f32) -> Result<Option<f32>> {}
impl<T: Fn([f32; 3], [f32; 3], f32) -> Result<Option<f32>>> Wall for T {}

/// Counts for the run report.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub(crate) struct Evidence {
    /// Lines cast through the level at an enemy in the reticle.
    pub looks: u32,
    pub clear_looks: u32,
    pub look_failures: u32,
    pub slowest_look_ms: f32,
}

/// One frame of the match, by player slot.
pub(super) struct Happened<'a> {
    pub seconds: f32,
    pub views: &'a [PlayerView; MAX_PLAYERS],
    /// Width over height of each view.
    pub aspects: [f32; MAX_PLAYERS],
    /// Where everyone stood before the frame's spawns.
    pub poses: [Option<PlayerPose>; MAX_PLAYERS],
    pub living: [bool; MAX_PLAYERS],
    pub accuracy: [Option<f32>; MAX_PLAYERS],
    /// Who fired a shot that the radar shows.
    pub fired: [bool; MAX_PLAYERS],
    pub radar: versus::Radar,
    pub scoreboard: [bool; MAX_PLAYERS],
    /// Damage that took health, with who caused it and to whom.
    pub hits: &'a [versus::Damage],
    pub events: &'a [versus::Event],
}

#[derive(Default)]
pub(super) struct MatchDisplay {
    displays: [Display; MAX_PLAYERS],
    /// Whether each player's last look at an enemy in the reticle was clear.
    clear: [bool; MAX_PLAYERS],
    shots: [LastShot; MAX_PLAYERS],
    next_look: [f32; MAX_PLAYERS],
    evidence: Evidence,
}

impl MatchDisplay {
    pub fn display(&self, slot: usize) -> Display {
        self.displays[slot]
    }

    pub fn evidence(&self) -> Evidence {
        self.evidence
    }

    /// `wall` gives the distance to the level from a point along a direction,
    /// up to a range.
    pub fn step(&mut self, wall: impl Wall, happened: &Happened) -> Result<()> {
        let mut kills = Vec::new();
        for event in happened.events {
            match *event {
                versus::Event::Spawned { slot, .. } => {
                    self.displays[slot].respawn();
                }
                versus::Event::Died { slot, killer } => kills.push(Kill {
                    killer,
                    victim: slot,
                }),
                versus::Event::Ended { .. } => {}
            }
        }
        for (slot, shot) in self.shots.iter_mut().enumerate() {
            let place = happened.poses[slot]
                .filter(|_| happened.fired[slot])
                .map(|pose| pose.position);
            shot.step(place, happened.seconds);
        }
        for slot in 0..MAX_PLAYERS {
            let hurt_from: Vec<_> = happened
                .hits
                .iter()
                .filter(|hit| hit.victim == slot)
                .filter_map(|hit| {
                    let from = happened.poses[hit.attacker?]?.position;
                    let to = happened.poses[slot]?.position;
                    Some((from[0] - to[0]).atan2(from[2] - to[2]))
                })
                .collect();
            let mut enemies = [None; versus::MAX_PLAYERS];
            let mut aimed = None;
            for (other, enemy) in enemies.iter_mut().enumerate().take(MAX_PLAYERS) {
                if other == slot || !happened.living[slot] || !happened.living[other] {
                    continue;
                }
                let view = &happened.views[slot];
                let (Some(own), Some(pose)) = (view.pose, happened.views[other].pose) else {
                    continue;
                };
                let body = Body::player(pose.position, happened.views[other].crouch);
                let aspect = happened.aspects[slot];
                aimed = aimed.or(aim_line(view, slot, other, body, aspect)?);
                let mark = match happened.radar {
                    versus::Radar::Off => None,
                    versus::Radar::WhileFiring => self.shots[other].mark(),
                    versus::Radar::Always => Some((pose.position, 1.)),
                };
                *enemy = mark.map(|(place, opacity)| Contact {
                    offset: std::array::from_fn(|i| place[i] - own.position[i]),
                    opacity,
                });
            }
            let on_enemy = self.clear_line(&wall, slot, aimed, happened.seconds);
            self.displays[slot].step(&Frame {
                seconds: happened.seconds,
                accuracy: happened.accuracy[slot],
                hit_enemy: happened
                    .hits
                    .iter()
                    .any(|hit| hit.attacker == Some(slot) && hit.victim != slot),
                on_enemy,
                scoreboard: happened.scoreboard[slot],
                hurt_from: &hurt_from,
                kills: &kills,
                enemies,
            });
        }
        Ok(())
    }

    /// Whether the level leaves the way to the enemy in the reticle free.
    fn clear_line(
        &mut self,
        wall: &impl Wall,
        slot: usize,
        aimed: Option<AimLine>,
        seconds: f32,
    ) -> bool {
        self.next_look[slot] -= seconds;
        let Some(line) = aimed else {
            self.clear[slot] = false;
            return false;
        };
        if self.next_look[slot] > 0. {
            return self.clear[slot];
        }
        self.next_look[slot] = LOOK_SECONDS;
        let started = Instant::now();
        let wall = wall(line.origin, line.direction, line.distance);
        let took = started.elapsed().as_secs_f32() * 1000.;
        self.evidence.looks += 1;
        self.evidence.slowest_look_ms = self.evidence.slowest_look_ms.max(took);
        self.clear[slot] = match wall {
            Ok(wall) => wall.is_none(),
            Err(error) => {
                if self.evidence.look_failures == 0 {
                    eprintln!("the reticle could not look through the level: {error:#}");
                }
                self.evidence.look_failures += 1;
                false
            }
        };
        self.evidence.clear_looks += u32::from(self.clear[slot]);
        self.clear[slot]
    }
}

/// From the eye to where the aim line meets an enemy.
#[derive(Debug, Clone, Copy)]
struct AimLine {
    origin: [f32; 3],
    direction: [f32; 3],
    distance: f32,
}

/// `None` when the player does not aim at the body. Walls are not tested.
fn aim_line(
    view: &PlayerView,
    slot: usize,
    other: usize,
    body: Body,
    aspect: f32,
) -> Result<Option<AimLine>> {
    let (Some(camera), Some(aim)) = (&view.camera, view.aim) else {
        return Ok(None);
    };
    let shot = Shot {
        shooter: slot,
        origin: camera.view.eye,
        direction: aim.direction(camera, aspect)?,
        range: RED_RANGE,
        damage: Falloff::flat(0.),
    };
    Ok(match resolve_shot(&shot, None, &[(other, body)]) {
        ShotEnd::Player(hit) => Some(AimLine {
            origin: shot.origin,
            direction: shot.direction,
            distance: hit.distance,
        }),
        _ => None,
    })
}

#[cfg(test)]
#[path = "tests/match_display.rs"]
mod tests;
