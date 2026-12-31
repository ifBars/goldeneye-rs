//! The guns one player carries, one of them in hand.
use super::{Ammo, Controls, FireMode, Perks, StepEvents, Weapon, WeaponSpec};
use anyhow::{Result, ensure};
use serde::Serialize;

/// Guns a player can carry, as in the original. Gadgets and grenades do not
/// count and are not kept here.
pub const MAX_GUNS: usize = 3;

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
    /// What the fire-mode button goes through besides the launcher.
    modes: Vec<FireMode>,
    mode: usize,
    /// A grenade launcher under the barrel, with its own numbers and rounds.
    launcher: Option<Weapon>,
    launching: bool,
}

impl Gun {
    /// A gun with a full magazine and reserve.
    pub fn full(id: GunId, spec: WeaponSpec) -> Result<Self> {
        Ok(Self {
            id,
            weapon: Weapon::new(spec)?,
            modes: vec![spec.mode],
            mode: 0,
            launcher: None,
            launching: false,
        })
    }

    /// Adds the other firing modes and a loaded launcher. The gun keeps the
    /// mode of its numbers.
    pub fn with_modes(
        mut self,
        others: impl IntoIterator<Item = FireMode>,
        launcher: Option<WeaponSpec>,
    ) -> Result<Self> {
        for mode in others {
            ensure!(mode != FireMode::Burst(0), "weapon burst holds no rounds");
            if !self.modes.contains(&mode) {
                self.modes.push(mode);
            }
        }
        self.launcher = launcher.map(Weapon::new).transpose()?;
        Ok(self)
    }

    /// Goes to the next firing mode, with the launcher last. Returns whether
    /// anything changed.
    fn next_mode(&mut self) -> bool {
        let count = self.modes.len() + usize::from(self.launcher.is_some());
        if count < 2 || self.active().firing() {
            return false;
        }
        self.active_mut().stow();
        let at = if self.launching {
            self.modes.len()
        } else {
            self.mode
        };
        let next = (at + 1) % count;
        self.launching = next == self.modes.len();
        if let Some(mode) = self.modes.get(next) {
            self.mode = next;
            self.weapon.set_mode(*mode);
        }
        true
    }

    fn weapons(&mut self) -> impl Iterator<Item = &mut Weapon> {
        std::iter::once(&mut self.weapon).chain(&mut self.launcher)
    }

    fn fit(&mut self, perks: Perks) {
        self.weapons().for_each(|weapon| weapon.fit(perks));
    }

    /// The launcher is what fires now.
    pub fn launching(&self) -> bool {
        self.launching
    }

    fn active(&self) -> &Weapon {
        self.launcher
            .as_ref()
            .filter(|_| self.launching)
            .unwrap_or(&self.weapon)
    }

    fn active_mut(&mut self) -> &mut Weapon {
        self.launcher
            .as_mut()
            .filter(|_| self.launching)
            .unwrap_or(&mut self.weapon)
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

    /// The numbers of what fires now.
    pub fn spec(&self) -> &WeaponSpec {
        self.active().spec()
    }

    /// The rounds of what fires now.
    pub fn ammo(&self) -> Ammo {
        self.active().ammo()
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

/// A switch as its watchers see it, in seconds since each half began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SwitchProgress {
    /// The gun in hand goes away.
    Lowering(f32),
    /// The gun in hand comes up.
    Raising(f32),
}

/// The two halves of a switch, with the seconds left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Switch {
    #[default]
    Idle,
    /// The gun in hand goes away, and `next` follows.
    Lowering { left: f32, next: usize },
    /// Out of use for a grenade or a melee.
    Away,
    /// The gun in hand comes up.
    Raising { left: f32 },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Arsenal {
    guns: Vec<Gun>,
    held: usize,
    switch: Switch,
    perks: Perks,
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

    /// Adds the loadout's perks. Full magazines are full after it too.
    pub fn with_perks(mut self, perks: Perks) -> Self {
        self.perks = perks;
        for weapon in self.guns.iter_mut().flat_map(Gun::weapons) {
            weapon.fit(perks);
            weapon.top_up();
        }
        self
    }

    pub fn perks(&self) -> Perks {
        self.perks
    }

    pub fn guns(&self) -> &[Gun] {
        &self.guns
    }

    pub fn held(&self) -> Option<&Gun> {
        self.guns.get(self.held)
    }

    /// A gun is in hand and neither reloading nor being switched.
    pub fn ready(&self) -> bool {
        !self.switching() && self.held().is_some_and(|gun| !gun.active().reloading())
    }

    /// Which half of a switch is running, and the seconds since it began.
    pub fn switch_progress(&self) -> Option<SwitchProgress> {
        let handling = self.held()?.spec().handling;
        match self.switch {
            Switch::Idle => None,
            // Out of sight, as after going all the way down.
            Switch::Away => Some(SwitchProgress::Lowering(handling.lower)),
            Switch::Lowering { left, .. } => {
                Some(SwitchProgress::Lowering((handling.lower - left).max(0.)))
            }
            Switch::Raising { left } => {
                Some(SwitchProgress::Raising((handling.raise - left).max(0.)))
            }
        }
    }

    /// Seconds into a running reload.
    pub fn reload_seconds(&self) -> Option<f32> {
        self.held()?.active().reload_seconds()
    }

    pub fn switching(&self) -> bool {
        self.switch != Switch::Idle
    }

    /// Advances the gun in hand by one frame. Nothing fires or reloads during a
    /// switch.
    pub fn step(&mut self, controls: Controls, dt: f32) -> StepEvents {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        match self.switch {
            Switch::Idle => {}
            Switch::Away => return StepEvents::default(),
            Switch::Lowering { left, next } => {
                let left = left - dt;
                self.switch = if left > 0. {
                    Switch::Lowering { left, next }
                } else {
                    self.held = next;
                    // The part of the frame past the end counts toward the rest.
                    self.raise(left)
                };
                return StepEvents::default();
            }
            Switch::Raising { left } => {
                let left = left - dt;
                self.switch = if left > 0. {
                    Switch::Raising { left }
                } else {
                    Switch::Idle
                };
                return StepEvents::default();
            }
        }
        self.guns
            .get_mut(self.held)
            .map(|gun| gun.active_mut().step(controls, dt))
            .unwrap_or_default()
    }

    /// Puts the gun in hand away for the next one. While it is still going
    /// away, another call only changes which gun comes up. Returns whether
    /// there is another gun.
    pub fn switch_next(&mut self) -> bool {
        let count = self.guns.len();
        if count < 2 || self.switch == Switch::Away {
            return false;
        }
        self.switch = if let Switch::Lowering { left, next } = self.switch {
            Switch::Lowering {
                left,
                next: (next + 1) % count,
            }
        } else {
            let weapon = self.guns[self.held].active_mut();
            weapon.stow();
            Switch::Lowering {
                left: weapon.spec().handling.lower,
                next: (self.held + 1) % count,
            }
        };
        true
    }

    /// Changes the firing mode of the gun in hand. Refused during a shot or a
    /// switch; a running reload is lost.
    pub fn next_mode(&mut self) -> bool {
        !self.switching() && self.guns.get_mut(self.held).is_some_and(Gun::next_mode)
    }

    /// Takes the gun out of use for a grenade or a melee, dropping any reload
    /// or switch.
    pub fn put_away(&mut self) {
        if let Some(gun) = self.guns.get_mut(self.held) {
            gun.active_mut().stow();
        }
        self.switch = Switch::Away;
    }

    /// Takes the gun out again after [`Self::put_away`].
    pub fn take_out(&mut self) {
        self.switch = self.raise(0.);
    }

    /// Uses the gun again at once after [`Self::put_away`].
    pub fn resume(&mut self) {
        self.switch = Switch::Idle;
    }

    /// The gun now in hand comes up, `late` seconds (negative) into it.
    fn raise(&self, late: f32) -> Switch {
        Switch::Raising {
            left: late + self.held().map_or(0., |gun| gun.spec().handling.raise),
        }
    }

    /// Offers a gun the player walked over. Ammunition for a carried gun and a
    /// gun there is room for are taken without a button. A new gun is not
    /// taken in hand unless the hands were empty.
    pub fn pick_up(&mut self, mut gun: Gun) -> Pickup {
        let same = self.guns.iter().position(|own| own.id == gun.id);
        if same.is_none() && self.guns.len() < MAX_GUNS {
            gun.fit(self.perks);
            self.guns.push(gun);
            return Pickup::Added;
        }
        let rounds = self.take_rounds(&mut gun);
        match (same.is_some(), rounds > 0) {
            (true, true) => Pickup::Ammunition { rounds, left: None },
            (true, false) | (false, true) => Pickup::Ammunition {
                rounds,
                left: Some(gun),
            },
            (false, false) => Pickup::NoRoom(gun),
        }
    }

    /// Moves the rounds of a gun lying in the level to the carried copy, one
    /// with the same attachments if there is one. Returns how many fitted; if
    /// any did, `gun` is left empty.
    pub(super) fn take_rounds(&mut self, gun: &mut Gun) -> u32 {
        let find = |same: &dyn Fn(&Gun) -> bool| self.guns.iter().position(same);
        let like = find(&|own| own.id == gun.id)
            .or_else(|| find(&|own| own.id.inventory_key == gun.id.inventory_key));
        let rounds = like.map_or(0, |at| {
            self.guns[at].weapon.add_reserve(gun.weapon.ammo().total())
        });
        if rounds > 0 {
            gun.weapon.set_ammo(Ammo::default());
        }
        rounds
    }

    /// Takes `gun` in hand in place of the current one, which is returned with
    /// its ammunition to be dropped.
    pub fn swap(&mut self, mut gun: Gun) -> Option<Gun> {
        gun.fit(self.perks);
        let dropped = match self.guns.get_mut(self.held) {
            Some(held) => {
                let mut dropped = std::mem::replace(held, gun);
                dropped.active_mut().stow();
                dropped.fit(Perks::default());
                Some(dropped)
            }
            None => {
                self.guns.push(gun);
                None
            }
        };
        self.switch = self.raise(0.);
        dropped
    }

    /// Takes away every gun whose inventory key is not one of `keys`. If that
    /// includes the one in hand, the first gun left comes up.
    pub fn keep_only(&mut self, keys: &[u32]) {
        let kept = |gun: &Gun| keys.contains(&gun.id.inventory_key);
        let held = self.held().filter(|gun| kept(gun)).map(Gun::id);
        let count = self.guns.len();
        self.guns.retain(kept);
        if self.guns.len() == count {
            return;
        }
        // A switch may be lowering towards a gun that is gone.
        let lowering = matches!(self.switch, Switch::Lowering { .. });
        self.held = held
            .and_then(|id| self.guns.iter().position(|gun| gun.id == id))
            .unwrap_or_default();
        if self.guns.is_empty() {
            self.switch = Switch::Idle;
        } else if held.is_none() || lowering {
            self.switch = self.raise(0.);
        }
    }

    /// Empties the arsenal, perks included, for a death and returns the gun in hand, the only one
    /// that is dropped.
    pub fn die(&mut self) -> Option<Gun> {
        let Self { mut guns, held, .. } = std::mem::take(self);
        let mut dropped = (held < guns.len()).then(|| guns.swap_remove(held))?;
        dropped.active_mut().stow();
        dropped.fit(Perks::default());
        Some(dropped)
    }
}
