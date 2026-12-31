//! Picking guns up: ones dropped by players and ones placed in a level.
//!
//! The rules follow a reading of the original's routines, never a comparison
//! with it. `docs/combat.md` lists what was chosen here instead.
use serde::Serialize;

use super::{Ammo, Gun, Loadout, UNLIMITED};

/// Both the distance and the height difference must be below this.
pub const DROPPED_REACH: f32 = 1.5;
/// Host bound: the oldest dropped gun goes when another needs its place.
const MAX_DROPPED: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct DroppedId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Dropped {
    pub id: DroppedId,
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
    /// False while switching weapons or in a melee, which refuse any pickup.
    pub allowed: bool,
}

/// What a pickup did for one player, for the HUD, sounds and the held weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub enum Taken {
    #[default]
    Nothing,
    /// Use would swap the gun in hand for this one.
    Prompt { key: u32 },
    /// Rounds went to the carried copy's reserve.
    Ammo { key: u32 },
    /// A gun was added without leaving the hand.
    Gun { key: u32 },
    /// The gun is now in hand.
    Swapped { key: u32 },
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

    pub fn drop_gun(&mut self, gun: Gun, position: [f32; 3]) -> DroppedId {
        if self.dropped.len() == MAX_DROPPED {
            self.dropped.remove(0);
        }
        let id = DroppedId(self.next);
        self.next += 1;
        self.dropped.push(Dropped { id, gun, position });
        id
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

    /// One player's frame at the dropped guns. A gun they own gives its rounds
    /// up by itself; any other waits for Use. A free slot changes nothing: no
    /// automatic grant was found for dropped guns.
    pub fn reach(&mut self, loadout: &mut Loadout, reach: Reach) -> Taken {
        let Some(index) = self.nearest(reach.position).filter(|_| reach.allowed) else {
            return Taken::Nothing;
        };
        let gun = &mut self.dropped[index].gun;
        let key = gun.key;
        if let Some(own) = loadout.owned_mut(gun) {
            let topped_up = take_rounds(own, &mut gun.ammo);
            if own.same_kind(gun) {
                if topped_up {
                    self.dropped.remove(index);
                    return Taken::Ammo { key };
                }
                return Taken::Nothing;
            }
            if topped_up {
                return Taken::Ammo { key };
            }
        }
        if !reach.use_pressed {
            return Taken::Prompt { key };
        }
        let taken = self.dropped.remove(index).gun;
        if let Some(old) = loadout.swap(taken) {
            self.drop_gun(old, reach.position);
        }
        Taken::Swapped { key }
    }
}

/// Moves a pickup's magazine and reserve into `own`'s reserve and says whether
/// any fitted.
fn take_rounds(own: &mut Gun, from: &mut Ammo) -> bool {
    let before = *from;
    from.reserve = own.stock(from.reserve);
    from.magazine = own.stock(from.magazine);
    *from != before
}

/// One player inside the reach of a gun placed in a level. `gun` is what is
/// left of it. Returns what happened and whether the pickup is used up; the
/// gun a swap replaces goes to `ground`.
pub fn take_placed(
    gun: &mut Gun,
    loadout: &mut Loadout,
    ground: &mut Ground,
    reach: Reach,
) -> (Taken, bool) {
    if !reach.allowed {
        return (Taken::Nothing, false);
    }
    let key = gun.key;
    let full = loadout.full();
    if let Some(own) = loadout.owned_mut(gun)
        && (own.same_kind(gun) || full)
    {
        let same = own.same_kind(gun);
        if take_rounds(own, &mut gun.ammo) {
            // It gives its rounds once, whether or not they all fitted.
            gun.ammo = Ammo {
                magazine: 0,
                reserve: 0,
            };
            return (Taken::Ammo { key }, same);
        }
        if same {
            return (Taken::Nothing, false);
        }
    }
    if !full {
        loadout.grant(*gun);
        return (Taken::Gun { key }, true);
    }
    if !reach.use_pressed {
        return (Taken::Prompt { key }, false);
    }
    if let Some(old) = loadout.swap(*gun) {
        ground.drop_gun(old, reach.position);
    }
    (Taken::Swapped { key }, true)
}

/// The ammunition of a placed gun that asks for a random fill. `rolls` are two
/// uniform numbers in `0..=1`; `share` is the weapon row's pair, 0.25 to 0.5
/// for ordinary guns.
pub fn random_fill(
    magazine_size: u32,
    reserve_limit: u32,
    share: [f32; 2],
    rolls: [f32; 2],
) -> Ammo {
    if reserve_limit == UNLIMITED {
        return Ammo {
            magazine: magazine_size,
            reserve: UNLIMITED,
        };
    }
    let between = |low: f32, high: f32, roll: f32| low + (high - low) * roll.clamp(0., 1.);
    let magazine = (magazine_size as f32 * between(0.25, 0.5, rolls[0])) as u32;
    let capacity = magazine_size.saturating_add(reserve_limit);
    let total = (capacity as f32 * between(share[0], share[1], rolls[1])) as u32;
    Ammo {
        magazine,
        reserve: total.saturating_sub(magazine).min(reserve_limit),
    }
}
