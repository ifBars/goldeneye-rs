//! Picking guns up: ones dropped by players and ones placed in a level.
//!
//! The rules follow a reading of the original's routines, never a comparison
//! with it. `docs/combat.md` lists what was chosen here instead.
use serde::Serialize;

use super::{Ammo, Arsenal, Gun, GunId, Pickup};

/// Both the distance and the height difference must be below this.
pub const DROPPED_REACH: f32 = 1.5;
/// The oldest dropped gun goes when another needs its place. Nothing else
/// removes one: no timer was found.
const MAX_DROPPED: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub struct Dropped {
    /// Never reused, so a view can follow one gun between frames.
    pub id: u64,
    pub gun: Gun,
    pub position: [f32; 3],
}

/// One player reaching for guns in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    pub position: [f32; 3],
    /// A fresh press. The original reads the held button, which on its own
    /// would swap back and forth every frame.
    pub use_pressed: bool,
}

/// What a pickup did for one player, for the HUD and sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub enum Taken {
    #[default]
    Nothing,
    /// Use would swap the gun in hand for this one.
    Prompt(GunId),
    /// Rounds went to the carried copy's reserve.
    Ammunition(GunId),
    /// A gun was added; the hand is unchanged.
    Added(GunId),
    /// The gun is now in hand.
    Swapped(GunId),
}

/// The guns lying in the level, shared by every player.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ground {
    dropped: Vec<Dropped>,
    next: u64,
}

impl Ground {
    pub fn dropped(&self) -> &[Dropped] {
        &self.dropped
    }

    pub fn clear(&mut self) {
        self.dropped.clear();
    }

    pub fn drop_gun(&mut self, gun: Gun, position: [f32; 3]) {
        if self.dropped.len() == MAX_DROPPED {
            self.dropped.remove(0);
        }
        self.dropped.push(Dropped {
            id: self.next,
            gun,
            position,
        });
        self.next += 1;
    }

    /// A death: the gun in hand falls with its exact contents and the rest of
    /// what the player carried is lost.
    pub fn drop_on_death(&mut self, arsenal: &mut Arsenal, position: [f32; 3]) {
        if let Some(held) = arsenal.drop_all().into_iter().next() {
            self.drop_gun(held, position);
        }
    }

    /// The nearest gun in reach. A tie keeps the older one.
    fn nearest(&self, position: [f32; 3]) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (index, dropped) in self.dropped.iter().enumerate() {
            let away: [f32; 3] = std::array::from_fn(|i| dropped.position[i] - position[i]);
            let squared: f32 = away.iter().map(|v| v * v).sum();
            if squared < DROPPED_REACH * DROPPED_REACH
                && away[1].abs() < DROPPED_REACH
                && best.is_none_or(|(_, nearest)| squared < nearest)
            {
                best = Some((index, squared));
            }
        }
        best.map(|(index, _)| index)
    }

    /// One player's frame at the dropped guns. A gun they carry gives its
    /// rounds up by itself; any other waits for Use. Room for another gun
    /// changes nothing: no automatic grant was found for dropped guns.
    pub fn reach(&mut self, arsenal: &mut Arsenal, reach: Reach) -> Taken {
        let Some(index) = self
            .nearest(reach.position)
            .filter(|_| !arsenal.switching())
        else {
            return Taken::Nothing;
        };
        let gun = &mut self.dropped[index].gun;
        let id = gun.id();
        let same = arsenal.guns().iter().any(|own| own.id() == id);
        if arsenal.take_rounds(gun) > 0 {
            if same {
                self.dropped.remove(index);
            }
            return Taken::Ammunition(id);
        }
        if same {
            return Taken::Nothing;
        }
        if !reach.use_pressed {
            return Taken::Prompt(id);
        }
        let gun = self.dropped.remove(index).gun;
        if let Some(old) = arsenal.swap(gun) {
            self.drop_gun(old, reach.position);
        }
        Taken::Swapped(id)
    }
}

/// One player inside the reach of a gun placed in a level. Returns what
/// happened and what is left of the gun, `None` once it is used up. The gun a
/// swap replaces goes to `ground`.
pub fn take_placed(
    gun: Gun,
    arsenal: &mut Arsenal,
    ground: &mut Ground,
    reach: Reach,
) -> (Taken, Option<Gun>) {
    if arsenal.switching() {
        return (Taken::Nothing, Some(gun));
    }
    let id = gun.id();
    match arsenal.pick_up(gun) {
        Pickup::Added => (Taken::Added(id), None),
        Pickup::Ammunition { rounds: 0, left } => (Taken::Nothing, left),
        Pickup::Ammunition { left, .. } => (Taken::Ammunition(id), left),
        Pickup::NoRoom(gun) if !reach.use_pressed => (Taken::Prompt(id), Some(gun)),
        Pickup::NoRoom(gun) => {
            if let Some(old) = arsenal.swap(gun) {
                ground.drop_gun(old, reach.position);
            }
            (Taken::Swapped(id), None)
        }
    }
}

/// The ammunition of a placed gun that asks for a random fill. `rolls` are two
/// uniform numbers in `0..=1`; `share` is the weapon row's pair, 0.25 to 0.5
/// for ordinary guns.
pub fn random_fill(magazine: u32, reserve: u32, share: [f32; 2], rolls: [f32; 2]) -> Ammo {
    let between = |[low, high]: [f32; 2], roll: f32| low + (high - low) * roll.clamp(0., 1.);
    let loaded = (magazine as f32 * between([0.25, 0.5], rolls[0])) as u32;
    let capacity = magazine.saturating_add(reserve);
    let total = (capacity as f32 * between(share, rolls[1])) as u32;
    Ammo {
        magazine: loaded,
        reserve: total.saturating_sub(loaded).min(reserve),
    }
}
