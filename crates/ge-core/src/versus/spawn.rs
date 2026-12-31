//! The original's free-for-all respawn choice, from static reading: discard
//! points next to a living player, then pick at random from the first group
//! that has any left.
//!
//! The original also checks placed explosives and mode objectives, which do not
//! exist here yet, so those checks always pass. Not reconstructed: the random
//! source, whether the angles are measured in three dimensions (they are
//! horizontal here), and what happens when every point is discarded.
use anyhow::{Result, ensure};

const OCCUPIED_RADIUS: f32 = 4.;
const OCCUPIED_HEIGHT: f32 = 2.;
const FAR_DISTANCE: f32 = 15.;
/// Players farther above or below than this do not count as near.
const FAR_HEIGHT: f32 = 3.;
const SEEN_DISTANCE: f32 = 20.;
const SEEN_COSINE: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Where a player stands or spawns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// The feet.
    pub position: [f32; 3],
    /// Euler y in radians; zero faces positive z.
    pub yaw: f32,
}

impl Pose {
    fn is_finite(&self) -> bool {
        self.yaw.is_finite() && self.position.iter().all(|value| value.is_finite())
    }

    /// Whether `other` lies within 45 degrees of this pose's facing.
    fn faces(&self, other: &Self) -> bool {
        let [x, _, z] = offset(self, other);
        let distance = x.hypot(z);
        x * self.yaw.sin() + z * self.yaw.cos() >= distance * SEEN_COSINE
    }
}

#[derive(Debug)]
pub(super) struct Chooser {
    poses: Vec<Pose>,
    random: u64,
}

impl Chooser {
    pub fn new(poses: Vec<Pose>, seed: u64) -> Result<Self> {
        ensure!(!poses.is_empty(), "a match needs at least one spawn point");
        ensure!(
            poses.iter().all(Pose::is_finite),
            "match spawn point is not finite"
        );
        Ok(Self {
            poses,
            random: seed,
        })
    }

    /// `living` holds the other living players, who are all enemies.
    pub fn choose(&mut self, living: &[Pose]) -> Pose {
        let group = {
            let free: Vec<Pose> = self
                .poses
                .iter()
                .copied()
                .filter(|pose| living.iter().all(|player| !occupied(pose, player)))
                .collect();
            let far = |pose: &Pose| living.iter().all(|player| is_far(pose, player));
            let unseen = |pose: &Pose| living.iter().all(|player| !is_seen(pose, player));
            let group = |test: &dyn Fn(&Pose) -> bool| -> Option<Vec<Pose>> {
                let passing: Vec<Pose> = free.iter().copied().filter(|pose| test(pose)).collect();
                (!passing.is_empty()).then_some(passing)
            };
            group(&|pose| far(pose) && unseen(pose))
                .or_else(|| group(&unseen))
                .or_else(|| group(&far))
                .or_else(|| group(&|_| true))
                .unwrap_or_else(|| self.poses.clone())
        };
        let pick = (self.next() % group.len() as u64) as usize;
        group[pick]
    }

    /// SplitMix64: any seed works and the sequence is the same everywhere.
    fn next(&mut self) -> u64 {
        self.random = self.random.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.random;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}

fn offset(from: &Pose, to: &Pose) -> [f32; 3] {
    [0, 1, 2].map(|axis| to.position[axis] - from.position[axis])
}

fn occupied(spawn: &Pose, player: &Pose) -> bool {
    let [x, y, z] = offset(spawn, player);
    x.hypot(z) <= OCCUPIED_RADIUS && y.abs() <= OCCUPIED_HEIGHT
}

fn is_far(spawn: &Pose, player: &Pose) -> bool {
    let [x, y, z] = offset(spawn, player);
    y.abs() > FAR_HEIGHT || x.hypot(y).hypot(z) > FAR_DISTANCE
}

fn is_seen(spawn: &Pose, player: &Pose) -> bool {
    let [x, y, z] = offset(spawn, player);
    x.hypot(y).hypot(z) <= SEEN_DISTANCE && (player.faces(spawn) || spawn.faces(player))
}

#[cfg(test)]
#[path = "spawn_tests.rs"]
mod tests;
