//! What one player carries: guns in order, and which one is in hand.
//!
//! The three-gun limit, the swap order and the attachment test follow the
//! original's pickup routines; see `docs/combat.md`.
use serde::Serialize;

use super::Ammo;

/// Guns a player carries. Gadgets and grenades do not count towards it.
pub const MAX_GUNS: usize = 3;
/// The original's word for a count that never runs out.
pub const UNLIMITED: u32 = 999_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Class {
    Gun,
    /// Gadgets, grenades and the bare-handed default. Never dropped.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Gun {
    /// The inventory key, `02xxxxxx`.
    pub key: u32,
    pub class: Class,
    /// Attachment bits as stored.
    pub attachments: u32,
    pub ammo: Ammo,
    pub launcher: u32,
    pub reserve_limit: u32,
}

impl Gun {
    pub fn same_kind(&self, other: &Self) -> bool {
        self.key == other.key && self.attachments == other.attachments
    }

    /// Moves as many of `rounds` into the reserve as fit and returns the rest.
    pub(super) fn stock(&mut self, rounds: u32) -> u32 {
        if self.ammo.reserve == UNLIMITED {
            return rounds;
        }
        if rounds == UNLIMITED {
            self.ammo.reserve = UNLIMITED;
            return 0;
        }
        let taken = rounds.min(self.reserve_limit.saturating_sub(self.ammo.reserve));
        self.ammo.reserve += taken;
        rounds - taken
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Loadout {
    guns: Vec<Gun>,
    /// Index into `guns`; meaningless while it is empty.
    current: usize,
}

impl Loadout {
    /// The first entry is in hand.
    pub fn new(guns: Vec<Gun>) -> Self {
        Self { guns, current: 0 }
    }

    pub fn guns(&self) -> &[Gun] {
        &self.guns
    }

    pub fn current(&self) -> Option<&Gun> {
        self.guns.get(self.current)
    }

    /// The gun in hand, for the owner to write ammunition back to.
    pub fn current_mut(&mut self) -> Option<&mut Gun> {
        self.guns.get_mut(self.current)
    }

    /// Takes the next entry in hand, wrapping. A host rule: the original's
    /// switch routine is not reconstructed.
    pub fn next(&mut self) {
        if !self.guns.is_empty() {
            self.current = (self.current + 1) % self.guns.len();
        }
    }

    pub fn full(&self) -> bool {
        self.guns.iter().filter(|g| g.class == Class::Gun).count() >= MAX_GUNS
    }

    /// Appends without changing the hand, unless it was empty.
    pub(super) fn grant(&mut self, gun: Gun) {
        self.guns.push(gun);
    }

    /// The carried copy of `gun`, preferring one with the same attachments.
    pub(super) fn owned_mut(&mut self, gun: &Gun) -> Option<&mut Gun> {
        let index = (self.guns.iter().position(|own| own.same_kind(gun)))
            .or_else(|| self.guns.iter().position(|own| own.key == gun.key))?;
        Some(&mut self.guns[index])
    }

    /// Puts `gun` in the place of the current one and in hand. The one it
    /// replaces is returned: the current gun or, with a gadget in hand, the
    /// next real gun. Without any gun to give up, it is appended.
    pub(super) fn swap(&mut self, gun: Gun) -> Option<Gun> {
        let count = self.guns.len();
        let place = (0..count)
            .map(|step| (self.current + step) % count)
            .find(|&index| self.guns[index].class == Class::Gun);
        match place {
            Some(index) => {
                self.current = index;
                Some(std::mem::replace(&mut self.guns[index], gun))
            }
            None => {
                self.guns.push(gun);
                self.current = count;
                None
            }
        }
    }
}
