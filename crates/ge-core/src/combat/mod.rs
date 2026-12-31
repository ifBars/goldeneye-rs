//! Per-player weapon state and shot resolution for the native host.
//!
//! These are stand-ins, not the reconstructed fire (`8014ce10`) and reload
//! (`8014dae0`) routines. Damage falloff and the body-part multipliers follow
//! the original's rules; see `docs/combat.md` for what is authored.
mod loadout;
mod pickup;
mod shot;
mod weapon;

pub use loadout::{Class, Gun, Loadout, MAX_GUNS, UNLIMITED};
pub use pickup::{
    DROPPED_REACH, Dropped, DroppedId, Ground, Reach, Taken, random_fill, take_placed,
};
pub use shot::{Body, HEAD_DAMAGE, Hit, LIMB_DAMAGE, STAND_IN_BODY, Shot, ShotEnd, resolve_shot};
pub use weapon::{Ammo, Controls, Falloff, STAND_IN_PISTOL, StepEvents, Weapon, WeaponSpec};

#[cfg(test)]
mod tests;
