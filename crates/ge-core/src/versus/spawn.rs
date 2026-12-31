//! Authored spawn choice: a random point among those farthest from the living
//! players. The original selection rule has not been read.
use anyhow::{Result, ensure};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnPose {
    pub position: [f32; 3],
    /// Euler y, in radians, as the player item stores it.
    pub yaw: f32,
}

#[derive(Debug)]
pub(super) struct Chooser {
    poses: Vec<SpawnPose>,
    random: u64,
}

impl Chooser {
    pub fn new(poses: Vec<SpawnPose>, seed: u64) -> Result<Self> {
        ensure!(!poses.is_empty(), "a match needs at least one spawn point");
        ensure!(
            poses
                .iter()
                .all(|pose| pose.yaw.is_finite() && pose.position.iter().all(|v| v.is_finite())),
            "match spawn point is not finite"
        );
        Ok(Self {
            poses,
            random: seed,
        })
    }

    pub fn choose(&mut self, occupied: &[[f32; 3]]) -> SpawnPose {
        let mut ranked: Vec<(f32, usize)> = self
            .poses
            .iter()
            .enumerate()
            .map(|(index, pose)| {
                let nearest = occupied
                    .iter()
                    .map(|&other| distance_squared(pose.position, other))
                    .fold(f32::INFINITY, f32::min);
                (nearest, index)
            })
            .collect();
        // Farthest first; the index keeps equal distances in a fixed order.
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        // With nobody to avoid every point is equally good.
        let candidates = if occupied.is_empty() {
            ranked.len()
        } else {
            ranked.len().div_ceil(3)
        };
        let pick = (self.next() % candidates as u64) as usize;
        self.poses[ranked[pick].1]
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

fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|axis| (a[axis] - b[axis]).powi(2)).sum()
}
