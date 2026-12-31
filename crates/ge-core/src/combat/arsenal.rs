//! The guns one player carries, one of them in hand.
use super::{Ammo, Controls, StepEvents, Weapon, WeaponSpec};
use anyhow::{Result, ensure};
use serde::Serialize;

/// Guns a player can carry, as in the original. Gadgets and grenades do not
/// count and are not kept here.
pub const MAX_GUNS: usize = 3;
/// Authored: the original's switch lasts as long as the arm animation.
const SWITCH_SECONDS: f32 = 0.5;

/// Which gun this is: two copies are the same only with equal attachments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GunId {
    pub inventory_key: u32,
    pub attachments: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gun {
    id: GunId,
    weapon: Weapon,
}

impl Gun {
    /// A gun with a full magazine and reserve.
    pub fn full(id: GunId, spec: WeaponSpec) -> Result<Self> {
        Ok(Self {
            id,
            weapon: Weapon::new(spec)?,
        })
    }

    /// A gun with the ammunition it was found or dropped with.
    pub fn with_ammo(id: GunId, spec: WeaponSpec, ammo: Ammo) -> Result<Self> {
        let mut gun = Self::full(id, spec)?;
        gun.weapon.set_ammo(ammo);
        Ok(gun)
    }

    pub fn id(&self) -> GunId {
        self.id
    }

    pub fn spec(&self) -> &WeaponSpec {
        self.weapon.spec()
    }

    pub fn ammo(&self) -> Ammo {
        self.weapon.ammo()
    }
}

/// What walking over a gun did.
#[derive(Debug, Clone, PartialEq)]
pub enum Pickup {
    /// The gun is now carried.
    Added,
    /// The same gun was carried: `rounds` went to its reserve. With `left`, the
    /// gun stays where it was: the reserve was full, or its attachments differ.
    Ammunition { rounds: u32, left: Option<Gun> },
    /// No room. [`Arsenal::swap`] trades it for the gun in hand.
    NoRoom(Gun),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Arsenal {
    guns: Vec<Gun>,
    held: usize,
    /// Seconds until the gun in hand is ready after a switch.
    switching: f32,
}

impl Arsenal {
    /// The first gun is in hand and ready.
    pub fn new(guns: Vec<Gun>) -> Result<Self> {
        ensure!(guns.len() <= MAX_GUNS, "too many guns to carry");
        ensure!(
            guns.iter()
                .enumerate()
                .all(|(at, gun)| guns[..at].iter().all(|other| other.id != gun.id)),
            "the same gun is carried twice"
        );
        Ok(Self {
            guns,
            ..Self::default()
        })
    }

    pub fn guns(&self) -> &[Gun] {
        &self.guns
    }

    pub fn held(&self) -> Option<&Gun> {
        self.guns.get(self.held)
    }

    /// A gun is in hand and neither reloading nor being switched.
    pub fn ready(&self) -> bool {
        !self.switching() && self.held().is_some_and(|gun| !gun.weapon.reloading())
    }

    /// How far a running switch or reload is, from 0 to 1.
    pub fn busy(&self) -> Option<f32> {
        if self.switching() {
            return Some(1. - self.switching / SWITCH_SECONDS);
        }
        self.held()?.weapon.reload_progress()
    }

    pub fn switching(&self) -> bool {
        self.switching > 0.
    }

    /// Advances the gun in hand by one frame. Nothing fires or reloads during a
    /// switch.
    pub fn step(&mut self, controls: Controls, dt: f32) -> StepEvents {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        if self.switching() {
            self.switching = (self.switching - dt).max(0.);
            return StepEvents::default();
        }
        self.guns
            .get_mut(self.held)
            .map(|gun| gun.weapon.step(controls, dt))
            .unwrap_or_default()
    }

    /// Takes the next gun in hand. Returns whether there was another one.
    pub fn switch_next(&mut self) -> bool {
        if self.guns.len() < 2 {
            return false;
        }
        self.guns[self.held].weapon.stow();
        self.held = (self.held + 1) % self.guns.len();
        self.switching = SWITCH_SECONDS;
        true
    }

    /// Offers a gun the player walked over. Ammunition for a carried gun and a
    /// gun there is room for are taken without a button. A new gun is not
    /// taken in hand unless the hands were empty.
    pub fn pick_up(&mut self, mut gun: Gun) -> Pickup {
        let same = self.guns.iter().position(|own| own.id == gun.id);
        if same.is_none() && self.guns.len() < MAX_GUNS {
            self.guns.push(gun);
            return Pickup::Added;
        }
        // Another version of a carried gun still gives its ammunition.
        let like = same.or_else(|| {
            self.guns
                .iter()
                .position(|own| own.id.inventory_key == gun.id.inventory_key)
        });
        let rounds = like.map_or(0, |at| self.guns[at].weapon.add_reserve(gun.ammo().total()));
        match (same.is_some(), rounds > 0) {
            (true, true) => Pickup::Ammunition { rounds, left: None },
            (true, false) => Pickup::Ammunition {
                rounds,
                left: Some(gun),
            },
            (false, true) => {
                gun.weapon.set_ammo(Ammo::default());
                Pickup::Ammunition {
                    rounds,
                    left: Some(gun),
                }
            }
            (false, false) => Pickup::NoRoom(gun),
        }
    }

    /// Takes `gun` in hand in place of the current one, which is returned with
    /// its ammunition to be dropped.
    pub fn swap(&mut self, gun: Gun) -> Option<Gun> {
        self.switching = SWITCH_SECONDS;
        match self.guns.get_mut(self.held) {
            Some(held) => {
                let mut dropped = std::mem::replace(held, gun);
                dropped.weapon.stow();
                Some(dropped)
            }
            None => {
                self.guns.push(gun);
                None
            }
        }
    }

    /// Empties the arsenal for a death and returns the gun in hand, the only one
    /// that is dropped.
    pub fn die(&mut self) -> Option<Gun> {
        let Self { mut guns, held, .. } = std::mem::take(self);
        let mut dropped = (held < guns.len()).then(|| guns.swap_remove(held))?;
        dropped.weapon.stow();
        Some(dropped)
    }
}
