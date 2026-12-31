//! What an enemy sees and remembers of the players.
use super::{CLOSE, Sight, Surroundings, Target, chest, wrap};

/// Time between two looks. The lines cost more here than in the original.
const LOOK_SECONDS: f32 = 0.1;

#[derive(Debug, Clone, Default)]
pub(super) struct Senses {
    /// The player in sight at the last look.
    seen: Option<usize>,
    /// Where a player was last known to be.
    known: Option<[f32; 3]>,
    next_look: f32,
    /// How long a player has been in sight.
    seen_seconds: f32,
}

pub(super) struct Looked {
    /// The player in sight, where it is now.
    pub target: Option<Target>,
    /// A player came into sight in this step.
    pub noticed: bool,
}

pub(super) fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    let [x, y, z] = std::array::from_fn(|i| a[i] - b[i]);
    f32::hypot(f32::hypot(x, y), z)
}

fn nearest(from: [f32; 3], targets: impl Iterator<Item = Target>) -> Option<Target> {
    targets.min_by(|a, b| apart(from, a.body.feet).total_cmp(&apart(from, b.body.feet)))
}

impl Senses {
    pub fn look(
        &mut self,
        eye: [f32; 3],
        yaw: f32,
        sight: Sight,
        seconds: f32,
        around: &mut Surroundings<'_>,
    ) -> Looked {
        let before = self.seen;
        self.next_look -= seconds;
        if self.next_look <= 0. {
            self.next_look = LOOK_SECONDS;
            let clear = &mut *around.clear;
            self.seen = nearest(
                eye,
                around.targets.iter().copied().filter(|target| {
                    let point = chest(&target.body);
                    let [x, y, z] = std::array::from_fn(|i| point[i] - eye[i]);
                    let distance = apart(eye, point);
                    let [more_sideways, more_upward] = if distance < CLOSE {
                        sight.close
                    } else {
                        [0.; 2]
                    };
                    distance <= sight.range
                        && wrap(f32::atan2(x, z) - yaw).abs() <= sight.sideways + more_sideways
                        && f32::atan2(y, f32::hypot(x, z)).abs() <= sight.upward + more_upward
                        && clear(eye, point)
                }),
            )
            .map(|target| target.slot);
        }
        let target = self.seen.and_then(|slot| {
            around
                .targets
                .iter()
                .copied()
                .find(|target| target.slot == slot)
        });
        match target {
            Some(target) => self.known = Some(chest(&target.body)),
            // Dead players are not on the list.
            None => self.seen = None,
        }
        self.seen_seconds = match (before, target) {
            (Some(slot), Some(target)) if slot == target.slot => self.seen_seconds + seconds,
            _ => 0.,
        };
        Looked {
            target,
            noticed: before.is_none() && target.is_some(),
        }
    }

    pub fn seen_seconds(&self) -> f32 {
        self.seen_seconds
    }

    pub fn learn(&mut self, slot: usize, targets: &[Target]) {
        if let Some(target) = targets.iter().find(|target| target.slot == slot) {
            self.known = Some(chest(&target.body));
        }
    }

    pub fn learn_nearest(&mut self, from: [f32; 3], targets: &[Target]) {
        self.known = nearest(from, targets.iter().copied()).map(|target| chest(&target.body));
    }

    pub fn known(&self) -> Option<[f32; 3]> {
        self.known
    }
}
