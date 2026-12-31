//! The live side of a split-screen match: the multiplayer map both players use
//! and the match rules that place them on it.
//!
//! The session still starts through the Tutorial, because only that level's
//! loader and player constructor are reconstructed. Before either player moves,
//! this map replaces the Tutorial's for collision, zones and drawing.
use super::split::{MAX_PLAYERS, PlayerPose};
use crate::mission::{MissionContext, arena};
use anyhow::{Context, Result, ensure};
use ge_assets::resource::GameAssets;
use ge_core::combat::Cause;
use ge_core::versus::{Damage, Event, Match, Pose, Rules, VersusStatus};
use serde::Serialize;

/// A player this far below where they last stood, without landing, has left the
/// map. Authored; about 1.7 seconds of falling.
const FALL_DEPTH: f32 = 15.;
/// How long a test run shows the result before its next match.
const RESTART_SECONDS: f32 = 10.;

/// Counts for the run report; no coordinates.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub(crate) struct Evidence {
    pub level: String,
    pub spawn_points: usize,
    /// The map's trigger objects: placed, solid and left out.
    pub objects: [usize; 3],
    pub spawns: u32,
    pub deaths: u32,
    /// The least health each player was hurt to without dying.
    pub lowest_health: [Option<f32>; MAX_PLAYERS],
    pub matches_ended: u32,
    /// The players are done with the result, and the session should end.
    pub left: bool,
    pub scores: [i32; MAX_PLAYERS],
    pub display: super::match_display::Evidence,
}

pub(super) struct Versus {
    pub map: MissionContext,
    game: Match,
    first_spawn: Pose,
    /// Height at which each player last stood or spawned.
    stood: [f32; MAX_PLAYERS],
    entered: bool,
    evidence: Evidence,
}

fn pose(player: PlayerPose) -> Pose {
    Pose {
        position: player.position,
        yaw: player.yaw,
    }
}

impl Versus {
    pub fn load(assets: &mut GameAssets, level: u32, rules: Rules, seed: u64) -> Result<Self> {
        let map = MissionContext::load_maps(assets, level)?;
        let spawns = arena::spawn_poses(&map)?;
        Self::new(map, level, spawns, rules, seed)
    }

    fn new(
        map: MissionContext,
        level: u32,
        spawns: Vec<Pose>,
        rules: Rules,
        seed: u64,
    ) -> Result<Self> {
        let first_spawn = *spawns
            .first()
            .context("the multiplayer level has no spawn points")?;
        ensure!(
            rules.players == MAX_PLAYERS,
            "match and split-screen player counts differ"
        );
        Ok(Self {
            evidence: Evidence {
                level: format!("{level:08x}"),
                spawn_points: spawns.len(),
                objects: map.props().counts(),
                ..Evidence::default()
            },
            map,
            game: Match::new(rules, spawns, seed)?,
            first_spawn,
            stood: [first_spawn.position[1]; MAX_PLAYERS],
            entered: false,
        })
    }

    /// Where the first player must stand before anyone moves on this map. The
    /// second player is copied from the first, so it follows. Returned until
    /// [`Self::enter`].
    pub fn entrance(&self) -> Option<Pose> {
        (!self.entered).then_some(self.first_spawn)
    }

    pub fn enter(&mut self) {
        self.entered = true;
    }

    /// The frame's rules, after both players have moved and shot. `hits` is all
    /// the damage of the frame, and `grounded` tells who stands on something.
    /// Apply the returned spawns. `continues` holds the Continue buttons after
    /// the end; without it, as in a test run, the next match starts by itself.
    pub fn step(
        &mut self,
        seconds: f32,
        poses: [PlayerPose; MAX_PLAYERS],
        grounded: [bool; MAX_PLAYERS],
        mut hits: Vec<Damage>,
        continues: Option<[Option<bool>; MAX_PLAYERS]>,
    ) -> Result<Vec<Event>> {
        if self.game.is_over() {
            self.game.step(seconds, &poses.map(pose))?;
            if let Some(held) = continues {
                self.evidence.left |= self.game.leaves(&held, seconds);
                return Ok(Vec::new());
            }
            if self.game.ended_seconds() < RESTART_SECONDS {
                return Ok(Vec::new());
            }
            self.game.restart();
        }
        for (victim, pose) in poses.iter().enumerate() {
            let height = pose.position[1];
            if grounded[victim] {
                self.stood[victim] = height;
            } else if height < self.stood[victim] - FALL_DEPTH {
                hits.push(Damage {
                    attacker: None,
                    victim,
                    amount: 1.,
                    cause: Cause::Fall,
                });
            }
        }
        let mut events = self.game.apply_hits(&hits)?;
        for hit in &hits {
            let health = self.game.health(hit.victim).filter(|left| *left > 0.);
            let lowest = &mut self.evidence.lowest_health[hit.victim];
            *lowest = match (*lowest, health) {
                (Some(old), Some(new)) => Some(old.min(new)),
                (old, new) => old.or(new),
            };
        }
        events.extend(self.game.step(seconds, &poses.map(pose))?);
        for event in &events {
            match event {
                Event::Spawned { slot, pose } => {
                    self.stood[*slot] = pose.position[1];
                    self.evidence.spawns += 1;
                }
                Event::Died { .. } => self.evidence.deaths += 1,
                Event::Ended { .. } => self.evidence.matches_ended += 1,
            }
        }
        for (slot, score) in self.evidence.scores.iter_mut().enumerate() {
            *score = self.game.status(slot).map_or(0, |status| status.score);
        }
        Ok(events)
    }

    /// Whether the player's input counts and shots can hit it.
    pub fn can_act(&self, slot: usize) -> bool {
        self.game.can_act(slot)
    }

    pub fn alive(&self, slot: usize) -> bool {
        self.game.alive(slot)
    }

    pub fn health(&self, slot: usize) -> Option<f32> {
        self.game.health(slot)
    }

    pub fn status(&self, slot: usize) -> Option<VersusStatus> {
        self.game.status(slot)
    }

    pub fn radar(&self) -> ge_core::versus::Radar {
        self.game.rules().radar
    }

    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

#[cfg(test)]
#[path = "tests/versus.rs"]
mod tests;
