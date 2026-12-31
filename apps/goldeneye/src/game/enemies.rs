//! The mission's enemies in the live level. Triggers decide when one exists and
//! `ge_core::enemies` what it wants; this module moves it over the level's
//! floor, resolves its shots and reports back to its trigger.
use super::{
    live_triggers::{CharacterOrder, CharacterReport},
    split::{MAX_PLAYERS, PlayerPose},
};
use anyhow::Result;
use ge_core::{
    combat::{Body, Falloff, GunId, Hit, Shot, ShotEnd, resolve_shot},
    enemies::{
        self, Enemy, Entrance, Mood, ROUSE_DISTANCE, Role, SHOT_LOUDNESS, SOLDIER, Signal,
        Surroundings, Target, Vitals, VitalsEvent,
    },
    mission::{catalog::Difficulty, triggers::TriggerId},
};
use serde::Serialize;
use std::{collections::HashMap, time::Instant};

/// The two Tutorial guards, by map row. Everyone else there comes in fighting.
const GUARD_ROWS: [u16; 2] = [54, 58];
/// How long a body stays. Authored.
const BODY_SECONDS: f32 = 8.;
/// Room an enemy keeps from walls and from other enemies.
const RADIUS: f32 = 0.35;
/// Heights above the feet: the step an enemy can climb, and where it feels
/// for walls.
const STEP_HEIGHT: f32 = 0.5;
const WALL_HEIGHT: f32 = 0.9;
/// A silent takedown's reach, height difference and facing, as in the original.
/// It also checks for room around the two, and plays an animation.
const TAKEDOWN_REACH: f32 = 2.;
const TAKEDOWN_RISE: f32 = 0.25;
const TAKEDOWN_ANGLE: f32 = 70. * std::f32::consts::PI / 180.;
/// Turns away from the straight way that are tried when it is blocked, first to
/// the side of the last detour. The widest lead away from a wall.
const DETOURS: [f32; 11] = [0., 0.8, 1.2, 1.6, 2., 2.4, -0.8, -1.2, -1.6, -2., -2.4];

/// What a spawner's row says about its character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    /// Key of its character definition.
    pub definition: u32,
    pub gun: GunId,
}

pub(super) type Cast = HashMap<TriggerId, Part>;

/// One enemy as the window draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Seen {
    /// The same for the enemy's whole life, and never used again.
    pub id: u32,
    pub row: u16,
    pub part: Option<Part>,
    pub position: [f32; 3],
    pub yaw: f32,
    /// Up is positive.
    pub pitch: f32,
    pub mood: Mood,
    pub crouched: bool,
    /// Shots fired so far.
    pub shots: u32,
    pub reload_seconds: Option<f32>,
    pub hit_seconds: Option<f32>,
    pub dead_seconds: Option<f32>,
}

/// Counts for the run report; no coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub(crate) struct Evidence {
    pub spawned: u32,
    pub removed: u32,
    pub living: usize,
    pub fighting: usize,
    pub died: u32,
    pub takedowns: u32,
    pub saw_player: u32,
    pub shots: u32,
    pub hits: u32,
    pub player_deaths: u32,
    /// Orders of the scripts that nothing here carries out.
    pub orders_ignored: u32,
    /// Lines that could not be tested against the level; they count as blocked.
    pub level_query_failures: u64,
    /// The longest one frame of all enemies took.
    pub slowest_step_ms: f32,
}

struct Resident {
    id: u32,
    trigger: TriggerId,
    row: u16,
    enemy: Enemy,
    /// Which way it went around the last thing in its way: 1 or -1.
    side: f32,
}

pub(super) struct Enemies {
    cast: Cast,
    difficulty: Difficulty,
    residents: Vec<Resident>,
    reports: Vec<(TriggerId, CharacterReport)>,
    vitals: [Vitals; MAX_PLAYERS],
    /// Where each player first stood, to return to after a death.
    starts: [Option<PlayerPose>; MAX_PLAYERS],
    random: u64,
    evidence: Evidence,
}

/// The level: distance along a line, if something is in reach.
pub(super) trait Level: FnMut([f32; 3], [f32; 3], f32) -> Result<Option<f32>> {}
impl<T: FnMut([f32; 3], [f32; 3], f32) -> Result<Option<f32>>> Level for T {}

impl Enemies {
    pub fn new(cast: Cast, difficulty: Difficulty) -> Self {
        Self {
            cast,
            difficulty,
            residents: Vec::new(),
            reports: Vec::new(),
            vitals: Default::default(),
            starts: Default::default(),
            random: 1,
            evidence: Evidence::default(),
        }
    }

    /// Everyone the level can spawn, to load what draws them.
    pub fn parts(&self) -> Vec<Part> {
        let mut parts: Vec<_> = self.cast.values().copied().collect();
        parts.sort_by_key(|part| (part.definition, part.gun.inventory_key));
        parts.dedup();
        parts
    }

    /// Carries out what the last trigger pass wants.
    pub fn follow(&mut self, orders: Vec<CharacterOrder>, targets: &[Target]) -> Result<()> {
        for order in orders {
            match order {
                CharacterOrder::Spawn {
                    trigger,
                    row,
                    position,
                    yaw,
                } => {
                    let role = if GUARD_ROWS.contains(&row) {
                        Role::Guard
                    } else {
                        Role::Attacker
                    };
                    let entrance = Entrance {
                        position,
                        yaw,
                        role,
                    };
                    self.evidence.spawned += 1;
                    self.residents.push(Resident {
                        id: self.evidence.spawned,
                        trigger,
                        row,
                        enemy: Enemy::new(entrance, SOLDIER)?,
                        side: 1.,
                    });
                }
                // The trigger already knows. A body lies on until its time.
                CharacterOrder::Remove(trigger) => {
                    let before = self.residents.len();
                    self.residents
                        .retain(|one| one.trigger != trigger || !one.enemy.alive());
                    self.evidence.removed += (before - self.residents.len()) as u32;
                }
                CharacterOrder::FacePlayer(trigger) => {
                    if let (Some(one), Some(target)) = (
                        self.residents.iter_mut().find(|one| one.trigger == trigger),
                        targets.first(),
                    ) {
                        one.enemy
                            .rouse(one.enemy.position(), f32::INFINITY, target.slot);
                    }
                }
                // Only levels after the Tutorial send these. See docs/enemies.md.
                CharacterOrder::Mode(..)
                | CharacterOrder::Bank(..)
                | CharacterOrder::Path { .. }
                | CharacterOrder::Use(..) => self.evidence.orders_ignored += 1,
            }
        }
        Ok(())
    }

    /// What to tell the triggers before their next pass, in order.
    pub fn take_reports(&mut self) -> Vec<(TriggerId, CharacterReport)> {
        std::mem::take(&mut self.reports)
    }

    /// The living, with the index [`Self::hit`] takes.
    pub fn bodies(&self) -> impl Iterator<Item = (usize, Body)> + '_ {
        self.residents
            .iter()
            .enumerate()
            .filter_map(|(index, one)| Some((index, one.enemy.body()?)))
    }

    /// A player's shot rang out.
    pub fn hear(&mut self, from: [f32; 3], slot: usize) {
        for one in &mut self.residents {
            one.enemy.rouse(from, SHOT_LOUDNESS, slot);
        }
    }

    /// A player's shot met the enemy at `index`. `gun` is the weapon's
    /// single-player damage.
    pub fn hit(&mut self, index: usize, hit: &Hit, gun: &Falloff) {
        let amount = enemies::damage(hit, gun, self.difficulty);
        let Some(one) = self.residents.get_mut(index) else {
            return;
        };
        let place = one.enemy.position();
        self.hurt(index, amount, hit.shooter);
        for other in &mut self.residents {
            other.enemy.rouse(place, ROUSE_DISTANCE, hit.shooter);
        }
    }

    fn hurt(&mut self, index: usize, amount: f32, slot: usize) {
        let one = &mut self.residents[index];
        if let Some(signal) = one.enemy.hurt(amount, slot) {
            self.evidence.died += 1;
            self.reports.push((one.trigger, report(signal)));
            self.reports.push((one.trigger, CharacterReport::Gone));
        }
    }

    /// Use, next to a calm enemy: kills the nearest one without a sound. False if
    /// none is in reach.
    pub fn take_down(&mut self, slot: usize, pose: PlayerPose, mut level: impl Level) -> bool {
        let chest = |[x, y, z]: [f32; 3]| [x, y + WALL_HEIGHT, z];
        let nearest = self
            .bodies()
            .filter(|(index, _)| self.residents[*index].enemy.mood() == Mood::Calm)
            .filter_map(|(index, body)| {
                let [x, y, z] = std::array::from_fn(|i| body.feet[i] - pose.position[i]);
                let distance = f32::hypot(x, z);
                // The angle between the player's heading and the way there.
                let (sin, cos) = pose.yaw.sin_cos();
                let off = f32::atan2(x * cos - z * sin, x * sin + z * cos).abs();
                let reached = distance <= TAKEDOWN_REACH
                    && y.abs() < TAKEDOWN_RISE
                    && off <= TAKEDOWN_ANGLE
                    && clear(
                        &mut |from, way, range| level(from, way, range).unwrap_or(Some(0.)),
                        chest(pose.position),
                        chest(body.feet),
                    );
                reached.then_some((index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((index, _)) = nearest else {
            return false;
        };
        self.evidence.takedowns += 1;
        self.hurt(index, 1., slot);
        true
    }

    pub fn alive(&self, slot: usize) -> bool {
        self.vitals[slot].alive()
    }

    pub fn health(&self, slot: usize) -> f32 {
        self.vitals[slot].health()
    }

    /// One frame of every enemy, after the players have moved and shot.
    /// Returns the damage each player takes.
    pub fn step(
        &mut self,
        seconds: f32,
        targets: &[Target],
        mut level: impl Level,
    ) -> [f32; MAX_PLAYERS] {
        let started = Instant::now();
        let mut taken = [0.; MAX_PLAYERS];
        let bodies: Vec<_> = targets
            .iter()
            .map(|target| (target.slot, target.body))
            .collect();
        let failures = &mut self.evidence.level_query_failures;
        let mut distance = |from, way, range| match level(from, way, range) {
            Ok(distance) => distance,
            Err(error) => {
                if *failures == 0 {
                    eprintln!("An enemy could not test a line against the level: {error:#}");
                }
                *failures += 1;
                Some(0.)
            }
        };
        let random = &mut self.random;
        for index in 0..self.residents.len() {
            let others: Vec<_> = self
                .residents
                .iter()
                .enumerate()
                .filter(|(other, one)| *other != index && one.enemy.alive())
                .map(|(_, one)| one.enemy.position())
                .collect();
            let one = &mut self.residents[index];
            let step = one.enemy.step(
                seconds,
                &mut Surroundings {
                    targets,
                    clear: &mut |from, to| clear(&mut distance, from, to),
                    draw: &mut || draw(random),
                },
            );
            for signal in step.signals {
                self.evidence.saw_player += u32::from(signal == Signal::SawPlayer);
                self.reports.push((one.trigger, report(signal)));
            }
            if step.walk != [0.; 2]
                && let Some(place) = walk(
                    one.enemy.position(),
                    step.walk,
                    &mut one.side,
                    &others,
                    &mut distance,
                )
            {
                one.enemy.set_position(place);
                self.reports
                    .push((one.trigger, CharacterReport::Moved(place)));
            }
            if let Some(shot) = step.shot {
                self.evidence.shots += 1;
                if let Some((slot, damage)) = land(&shot, &bodies, &mut distance) {
                    self.evidence.hits += 1;
                    taken[slot] += damage * enemies::damage_to_player(self.difficulty);
                }
            }
        }
        self.residents.retain(|one| {
            one.enemy
                .dead_seconds()
                .is_none_or(|seconds| seconds < BODY_SECONDS)
        });
        let took = started.elapsed().as_secs_f32() * 1000.;
        self.evidence.slowest_step_ms = self.evidence.slowest_step_ms.max(took);
        taken
    }

    /// The players' health after one frame's damage. Returns who has to be put
    /// back where they started.
    pub fn hurt_players(
        &mut self,
        damage: [f32; MAX_PLAYERS],
        poses: [Option<PlayerPose>; MAX_PLAYERS],
        seconds: f32,
    ) -> [Option<PlayerPose>; MAX_PLAYERS] {
        std::array::from_fn(|slot| {
            let start = &mut self.starts[slot];
            *start = start.or(poses[slot]);
            match self.vitals[slot].step(damage[slot], seconds)? {
                VitalsEvent::Died => {
                    self.evidence.player_deaths += 1;
                    None
                }
                VitalsEvent::Returned => *start,
            }
        })
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.residents
            .iter()
            .map(|one| Seen {
                id: one.id,
                row: one.row,
                part: self.cast.get(&one.trigger).copied(),
                position: one.enemy.position(),
                yaw: one.enemy.yaw(),
                pitch: one.enemy.pitch(),
                mood: one.enemy.mood(),
                crouched: false,
                shots: one.enemy.shots(),
                reload_seconds: one.enemy.reload_seconds(),
                hit_seconds: one.enemy.hit_seconds(),
                dead_seconds: one.enemy.dead_seconds(),
            })
            .collect()
    }

    pub fn evidence(&self) -> Evidence {
        let living = || self.residents.iter().filter(|one| one.enemy.alive());
        Evidence {
            living: living().count(),
            fighting: living()
                .filter(|one| one.enemy.mood() == Mood::Combat)
                .count(),
            ..self.evidence
        }
    }
}

fn report(signal: Signal) -> CharacterReport {
    let (event, word) = signal.event();
    CharacterReport::Event {
        event,
        word: word.unwrap_or(0),
    }
}

/// A random number from 0 to 1 (SplitMix64). It is the host's own and leaves
/// the original's random sequence alone.
fn draw(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut x = *state;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 40) as f32 / 0x100_0000 as f32
}

type Distance<'a> = &'a mut dyn FnMut([f32; 3], [f32; 3], f32) -> Option<f32>;

fn clear(distance: Distance<'_>, from: [f32; 3], to: [f32; 3]) -> bool {
    let way: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let length = way.iter().map(|part| part * part).sum::<f32>().sqrt();
    length < 1e-3 || distance(from, way.map(|part| part / length), length).is_none()
}

/// The player a shot hits and its damage, without a body part: how the
/// original weighs those for an enemy's shot is not known.
fn land(shot: &Shot, bodies: &[(usize, Body)], distance: Distance<'_>) -> Option<(usize, f32)> {
    let level = distance(shot.origin, shot.direction, shot.range);
    match resolve_shot(shot, level, bodies) {
        ShotEnd::Player(hit) => Some((hit.target, shot.damage.at(hit.distance))),
        _ => None,
    }
}

/// Where one step ends: on the floor, clear of walls and of others. Blocked
/// ways are tried to either side; `None` stays put.
fn walk(
    from: [f32; 3],
    step: [f32; 2],
    side: &mut f32,
    others: &[[f32; 3]],
    distance: Distance<'_>,
) -> Option<[f32; 3]> {
    let length = step[0].hypot(step[1]);
    let apart = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[2] - b[2]);
    let (place, turn) = DETOURS.into_iter().find_map(|turn| {
        let turn = turn * *side;
        let (sin, cos) = turn.sin_cos();
        let [x, z] = step.map(|part| part / length);
        let way = [x * cos + z * sin, 0., z * cos - x * sin];
        let chest = [from[0], from[1] + WALL_HEIGHT, from[2]];
        if distance(chest, way, length + RADIUS).is_some() {
            return None;
        }
        // Slanting towards a wall must not end up closer to it.
        let beside = std::array::from_fn(|i| chest[i] + way[i] * length);
        if turn != 0. && distance(beside, [x, 0., z], RADIUS).is_some() {
            return None;
        }
        let over = [
            from[0] + way[0] * length,
            from[1] + STEP_HEIGHT,
            from[2] + way[2] * length,
        ];
        // Zero is a line that failed or began in something solid, not a floor.
        let down = distance(over, [0., -1., 0.], STEP_HEIGHT * 2.).filter(|down| *down > 0.)?;
        let place = [over[0], over[1] - down, over[2]];
        // Two who start too close may still walk apart.
        let free = others.iter().all(|&other| {
            apart(place, other) >= RADIUS * 2. || apart(place, other) >= apart(from, other)
        });
        free.then_some((place, turn))
    })?;
    if turn != 0. {
        *side = turn.signum();
    }
    Some(place)
}

#[cfg(test)]
#[path = "tests/enemies.rs"]
mod tests;
