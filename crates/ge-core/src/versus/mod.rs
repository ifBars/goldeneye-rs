//! Rules for a small local versus match: health, death, respawn, score and the
//! end of the match.
//!
//! This is a native mode, not a reconstruction of the original's match flow.
//! The respawn delay, score and time limits, scoring, health recovery and
//! the free-for-all spawn choice follow the original's default mode, from static
//! reading. Spawn protection and calling a tie a draw are authored.
//! The match never moves a player or reads a device: the caller applies the
//! returned events and supplies poses, elapsed time and damage.
mod ending;
mod map;
mod setup;
mod spawn;

use crate::combat::Cause;
use anyhow::{Result, ensure};
pub use ending::Choice as EndingChoice;
pub use map::VersusMap;
pub use setup::{Choice, Listed, MatchSetup, Mode, SplitLayout};
pub use spawn::Pose;

/// A player at or below this fraction of full health dies, as in the original.
const DEATH_HEALTH: f32 = 0.001;

/// Most players in one local match.
pub const MAX_PLAYERS: usize = 4;

/// Whom each player's radar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Radar {
    /// There is no radar.
    Off,
    /// Only where an opponent last fired, for a few seconds.
    WhileFiring,
    #[default]
    Always,
}

/// Match settings. `None` turns the matching rule off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// Golden Gun has no rules of its own yet and plays like Conflict.
    pub mode: Mode,
    pub players: usize,
    /// First player whose score reaches this wins. Unused while `lives` is set.
    pub target_score: i32,
    /// Deaths each player can afford, the last one included. The last player
    /// with a life left wins, as in the original's You Only Live Twice.
    pub lives: Option<u32>,
    pub time_limit_seconds: Option<f32>,
    pub respawn_seconds: f32,
    /// Time after a spawn during which damage is ignored.
    pub spawn_protection_seconds: f32,
    pub regeneration: Option<Regeneration>,
    pub radar: Radar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regeneration {
    /// Time without damage before health starts to return.
    pub delay_seconds: f32,
    /// Fraction of full health restored per second.
    pub per_second: f32,
}

impl Rules {
    /// Two-player defaults: the original's values, with an authored spawn
    /// protection.
    pub const DEFAULT: Self = Self {
        mode: Mode::Conflict,
        players: 2,
        target_score: 10,
        lives: None,
        time_limit_seconds: Some(600.),
        respawn_seconds: 4.5,
        spawn_protection_seconds: 1.5,
        regeneration: Some(Regeneration {
            delay_seconds: 4.,
            per_second: 0.18,
        }),
        radar: Radar::Always,
    };

    fn validate(&self) -> Result<()> {
        let valid = |value: f32| value.is_finite() && value >= 0.;
        ensure!(
            (1..=MAX_PLAYERS).contains(&self.players),
            "a local match needs one to four players"
        );
        ensure!(self.target_score > 0, "match target score is not positive");
        ensure!(
            self.lives.is_none_or(|lives| lives > 0 && self.players > 1),
            "a match with lives needs at least one life and two players"
        );
        ensure!(
            valid(self.respawn_seconds)
                && valid(self.spawn_protection_seconds)
                && self
                    .time_limit_seconds
                    .is_none_or(|limit| valid(limit) && limit > 0.)
                && self
                    .regeneration
                    .is_none_or(|rule| valid(rule.delay_seconds) && valid(rule.per_second)),
            "match rule times must be finite and not negative"
        );
        Ok(())
    }
}

/// Damage one player took this frame, as a fraction of full health.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damage {
    /// `None` for the world, such as a fall. Dying to it counts as a suicide.
    pub attacker: Option<usize>,
    pub victim: usize,
    pub amount: f32,
    pub cause: Cause,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// Place the player here with full health and a fresh weapon.
    Spawned {
        slot: usize,
        pose: Pose,
    },
    Died {
        slot: usize,
        killer: Option<usize>,
    },
    Ended {
        /// `None` is a draw.
        winner: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchResult {
    Won,
    Lost,
    Draw,
}

/// What one player's half of the screen shows about the match.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VersusStatus {
    pub score: i32,
    /// The best score among the other players.
    pub opponent_score: i32,
    pub target_score: i32,
    pub remaining_seconds: Option<f32>,
    /// Time until this player returns, while dead.
    pub respawn_seconds: Option<f32>,
    pub result: Option<MatchResult>,
    /// This player's place in `standings`.
    pub slot: usize,
    pub standings: [Option<Standing>; MAX_PLAYERS],
    /// While dead in a running match.
    pub death: Option<Death>,
    pub radar: Radar,
    /// Time since the match ended.
    pub ended_seconds: Option<f32>,
    /// Whether this player can press Continue, or has.
    pub ending: ending::Choice,
}

/// One scoreboard row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub kills: u32,
    pub deaths: u32,
    pub score: i32,
    /// Lives left, in a match that counts them.
    pub lives: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Death {
    /// `None` for a suicide.
    pub killer: Option<usize>,
    /// Time since it happened.
    pub seconds: f32,
}

#[derive(Debug, Clone, Copy)]
struct Player {
    health: f32,
    score: i32,
    kills: u32,
    deaths: u32,
    lives: Option<u32>,
    killer: Option<usize>,
    /// Remaining respawn delay; `None` while alive.
    respawn: Option<f32>,
    protection: f32,
    since_damage: f32,
}

impl Player {
    const fn new(lives: Option<u32>) -> Self {
        Self {
            health: 0.,
            score: 0,
            kills: 0,
            deaths: 0,
            lives,
            killer: None,
            respawn: Some(0.),
            protection: 0.,
            since_damage: 0.,
        }
    }

    /// Out of lives, and out of the match.
    fn is_out(&self) -> bool {
        self.lives == Some(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Built or restarted; the next step spawns everyone.
    Waiting,
    Running,
    Ended {
        winner: Option<usize>,
    },
}

#[derive(Debug)]
pub struct Match {
    rules: Rules,
    players: Vec<Player>,
    spawns: spawn::Chooser,
    elapsed: f32,
    ended_seconds: f32,
    ending: ending::Ending,
    phase: Phase,
}

impl Match {
    /// The first [`Self::step`] spawns every player.
    pub fn new(rules: Rules, spawns: Vec<Pose>, seed: u64) -> Result<Self> {
        rules.validate()?;
        Ok(Self {
            players: vec![Player::new(rules.lives); rules.players],
            spawns: spawn::Chooser::new(spawns, seed)?,
            rules,
            elapsed: 0.,
            ended_seconds: 0.,
            ending: Default::default(),
            phase: Phase::Waiting,
        })
    }

    /// Clears scores and the clock; the next step spawns every player again.
    pub fn restart(&mut self) {
        self.players.fill(Player::new(self.rules.lives));
        self.elapsed = 0.;
        self.ended_seconds = 0.;
        self.ending = Default::default();
        self.phase = Phase::Waiting;
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Time since the match ended; 0 while it runs.
    pub fn ended_seconds(&self) -> f32 {
        self.ended_seconds
    }

    /// One frame of the players' Continue buttons once the match is over, after
    /// [`Self::step`]. `None` stands for a player without controls, who cannot
    /// hold the others up. True once the match should leave.
    pub fn leaves(&mut self, held: &[Option<bool>], seconds: f32) -> bool {
        self.is_over()
            && self
                .ending
                .step(self.players.len(), held, self.ended_seconds, seconds)
    }

    pub fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Ended { .. })
    }

    /// Whether the player is alive and the match accepts input.
    pub fn can_act(&self, slot: usize) -> bool {
        self.phase == Phase::Running && self.alive(slot)
    }

    pub fn alive(&self, slot: usize) -> bool {
        self.players
            .get(slot)
            .is_some_and(|player| player.respawn.is_none())
    }

    /// Fraction of full health, 0 to 1. `None` for an unknown slot.
    pub fn health(&self, slot: usize) -> Option<f32> {
        self.players.get(slot).map(|player| player.health)
    }

    pub fn deaths(&self, slot: usize) -> Option<u32> {
        self.players.get(slot).map(|player| player.deaths)
    }

    pub fn status(&self, slot: usize) -> Option<VersusStatus> {
        let player = self.players.get(slot)?;
        let result = match self.phase {
            Phase::Ended { winner: None } => Some(MatchResult::Draw),
            Phase::Ended { winner: Some(won) } if won == slot => Some(MatchResult::Won),
            Phase::Ended { .. } => Some(MatchResult::Lost),
            _ => None,
        };
        Some(VersusStatus {
            score: player.score,
            opponent_score: self
                .players
                .iter()
                .enumerate()
                .filter(|&(other, _)| other != slot)
                .map(|(_, other)| other.score)
                .max()
                .unwrap_or(0),
            target_score: self.rules.target_score,
            remaining_seconds: self
                .rules
                .time_limit_seconds
                .map(|limit| (limit - self.elapsed).max(0.)),
            respawn_seconds: player
                .respawn
                .filter(|_| result.is_none() && !player.is_out()),
            result,
            slot,
            standings: std::array::from_fn(|slot| {
                self.players.get(slot).map(|player| Standing {
                    kills: player.kills,
                    deaths: player.deaths,
                    score: player.score,
                    lives: player.lives,
                })
            }),
            death: player
                .respawn
                .filter(|_| self.phase == Phase::Running)
                .map(|left| Death {
                    killer: player.killer,
                    seconds: self.rules.respawn_seconds - left,
                }),
            radar: self.rules.radar,
            ended_seconds: self.is_over().then_some(self.ended_seconds),
            ending: self.ending.choice(slot, self.is_over(), self.ended_seconds),
        })
    }

    /// Applies one frame's damage together. Everyone alive at the start of the
    /// call can be credited, so two players can kill each other at once.
    pub fn apply_hits(&mut self, hits: &[Damage]) -> Result<Vec<Event>> {
        for hit in hits {
            ensure!(
                hit.victim < self.players.len()
                    && hit.attacker.is_none_or(|slot| slot < self.players.len()),
                "match damage names an unknown player"
            );
            ensure!(
                hit.amount.is_finite() && hit.amount >= 0.,
                "match damage must be finite and not negative"
            );
        }
        let mut events = Vec::new();
        if self.phase != Phase::Running {
            return Ok(events);
        }
        for hit in hits {
            let victim = &mut self.players[hit.victim];
            if victim.respawn.is_some() || victim.protection > 0. || hit.amount == 0. {
                continue;
            }
            victim.health = (victim.health - hit.amount).max(0.);
            victim.since_damage = 0.;
            if victim.health > DEATH_HEALTH {
                continue;
            }
            victim.health = 0.;
            victim.deaths += 1;
            victim.lives = victim.lives.map(|lives| lives.saturating_sub(1));
            victim.respawn = Some(self.rules.respawn_seconds);
            // The original's score is kills minus suicides.
            let killer = hit.attacker.filter(|&slot| slot != hit.victim);
            match killer {
                Some(slot) => {
                    victim.killer = Some(slot);
                    self.players[slot].score += 1;
                    self.players[slot].kills += 1;
                }
                None => {
                    victim.killer = None;
                    victim.score -= 1;
                }
            }
            events.push(Event::Died {
                slot: hit.victim,
                killer,
            });
        }
        let decided = if self.rules.lives.is_some() {
            self.players
                .iter()
                .filter(|player| !player.is_out())
                .count()
                <= 1
        } else {
            let target = self.rules.target_score;
            self.players.iter().any(|player| player.score >= target)
        };
        if decided {
            self.end(&mut events);
        }
        Ok(events)
    }

    /// Advances timers once per frame, after the players have moved.
    /// `poses` holds where each player stands, by slot.
    pub fn step(&mut self, seconds: f32, poses: &[Pose]) -> Result<Vec<Event>> {
        ensure!(
            seconds.is_finite() && seconds >= 0.,
            "match step time must be finite and not negative"
        );
        ensure!(
            poses.len() == self.players.len(),
            "match pose count differs from its players"
        );
        let mut events = Vec::new();
        match self.phase {
            Phase::Ended { .. } => {
                self.ended_seconds += seconds;
                return Ok(events);
            }
            Phase::Waiting => self.phase = Phase::Running,
            Phase::Running => {
                self.elapsed += seconds;
                self.advance_players(seconds);
            }
        }
        if self
            .rules
            .time_limit_seconds
            .is_some_and(|limit| self.elapsed >= limit)
        {
            self.end(&mut events);
            return Ok(events);
        }
        // Players who spawn in this step count for the next one's choice.
        let mut living: Vec<Pose> = poses
            .iter()
            .zip(&self.players)
            .filter(|(_, player)| player.respawn.is_none())
            .map(|(&pose, _)| pose)
            .collect();
        for (slot, player) in self.players.iter_mut().enumerate() {
            if player.is_out() || player.respawn.is_none_or(|left| left > 0.) {
                continue;
            }
            let pose = self.spawns.choose(&living);
            living.push(pose);
            *player = Player {
                health: 1.,
                respawn: None,
                protection: self.rules.spawn_protection_seconds,
                since_damage: 0.,
                ..*player
            };
            events.push(Event::Spawned { slot, pose });
        }
        Ok(events)
    }

    fn advance_players(&mut self, seconds: f32) {
        for player in &mut self.players {
            if let Some(left) = &mut player.respawn {
                *left = (*left - seconds).max(0.);
                continue;
            }
            player.protection = (player.protection - seconds).max(0.);
            let before = player.since_damage;
            player.since_damage += seconds;
            if let Some(rule) = self.rules.regeneration {
                // Only the part of this step past the delay restores health.
                let active = player.since_damage - rule.delay_seconds.max(before);
                if active > 0. {
                    player.health = (player.health + active * rule.per_second).min(1.);
                }
            }
        }
    }

    /// The most lives left wins, or the best score where lives are not
    /// counted. The original's tie-break is not known.
    fn end(&mut self, events: &mut Vec<Event>) {
        let standing = |player: &Player| match player.lives {
            Some(lives) => i64::from(lives),
            None => i64::from(player.score),
        };
        let best = self.players.iter().map(standing).max().unwrap_or(0);
        let mut leaders =
            (0..self.players.len()).filter(|&slot| standing(&self.players[slot]) == best);
        let first = leaders.next();
        let winner = first.filter(|_| leaders.next().is_none());
        self.phase = Phase::Ended { winner };
        events.push(Event::Ended { winner });
    }
}

#[cfg(test)]
mod tests;
