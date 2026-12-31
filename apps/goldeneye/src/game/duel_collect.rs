//! Authored inputs that send the duel's first player to every gun the second
//! one drops, and back. The pickup itself is the ordinary match's.
use super::split::PlayerPose;
use ge_core::{
    combat::{Arsenal, Taken},
    input::{Buttons, ControlDevice},
};

/// Close enough to stand on the gun or at the start, in metres.
const ARRIVED: f32 = 0.5;
/// Frames before a gun that cannot be reached is given up.
const PATIENCE: u32 = 600;

#[derive(Debug, Default)]
pub(super) struct Collect {
    /// The gun to fetch, and the frames left for it.
    errand: Option<([f32; 3], u32)>,
    /// Where the walk started.
    home: Option<[f32; 3]>,
    /// The last frame asked for Use, so press it now.
    wanted: bool,
    /// Guns handed to the second player so far.
    victims: usize,
}

impl Collect {
    /// The guns for a spawn. The first player carries only the loadout's first
    /// gun and the second carries one, a different one each time. So some drops
    /// give ammunition and others ask for a swap.
    pub fn guns(&mut self, slot: usize, loadout: &Arsenal) -> Arsenal {
        let guns = loadout.guns();
        let pick = if slot == 0 {
            self.errand = None;
            self.home = None;
            0
        } else {
            self.victims += 1;
            (self.victims - 1) % guns.len().max(1)
        };
        let one = guns.get(pick).cloned().into_iter().collect();
        Arsenal::new(one).unwrap_or_else(|_| loadout.clone())
    }

    /// The second player fell at `gun` while the first stood at `from`.
    pub fn dropped(&mut self, gun: [f32; 3], from: [f32; 3]) {
        self.errand = Some((gun, PATIENCE));
        self.home.get_or_insert(from);
    }

    /// The first player's movement stick. The duel never turns, and the second
    /// player falls straight ahead, so forward and back are enough.
    pub fn stick(&mut self, pose: Option<PlayerPose>) -> [f32; 2] {
        let Some(pose) = pose else {
            return [0.; 2];
        };
        if let Some((_, left)) = &mut self.errand {
            *left -= 1;
            if *left == 0 {
                self.errand = None;
            }
        }
        let Some(target) = self.errand.map(|(gun, _)| gun).or(self.home) else {
            return [0.; 2];
        };
        let [x, z] = [0, 2].map(|axis| target[axis] - pose.position[axis]);
        let ahead = x * pose.yaw.sin() + z * pose.yaw.cos();
        [
            0.,
            if ahead.abs() < ARRIVED {
                0.
            } else {
                ahead.signum()
            },
        ]
    }

    /// The first player's buttons at the dropped guns: Use, for one frame after
    /// a swap was offered.
    pub fn held(&self) -> Option<(ControlDevice, Buttons)> {
        let buttons = if self.wanted {
            Buttons::A
        } else {
            Buttons::default()
        };
        Some((ControlDevice::Remote, buttons))
    }

    /// What this frame's reach did. The gun left behind by a swap is not taken
    /// back.
    pub fn reached(&mut self, taken: Taken) {
        self.wanted = matches!(taken, Taken::Prompt(_)) && self.errand.is_some() && !self.wanted;
        if matches!(taken, Taken::Ammunition(_) | Taken::Swapped(_)) {
            self.errand = None;
        }
    }
}

#[cfg(test)]
#[path = "tests/duel_collect.rs"]
mod tests;
