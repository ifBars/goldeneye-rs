//! Per-player weapon state and shot resolution for the native host.
//!
//! These are stand-ins, not the reconstructed fire (`8014ce10`) and reload
//! (`8014dae0`) routines. Damage falloff and the body-part multipliers follow
//! the original's rules; see `docs/combat.md` for what is authored.
mod arsenal;
mod pickup;
mod shot;
mod weapon;

pub use arsenal::{Arsenal, Gun, GunId, MAX_GUNS, Pickup};
pub use pickup::{DROPPED_REACH, Dropped, Ground, Reach, Taken, random_fill, take_placed};
pub use shot::{Body, HEAD_DAMAGE, Hit, LIMB_DAMAGE, STAND_IN_BODY, Shot, ShotEnd, resolve_shot};
pub use weapon::{
    Ammo, Controls, Falloff, FireMode, STAND_IN_PISTOL, StepEvents, Weapon, WeaponSpec,
};

#[cfg(test)]
#[path = "tests/arsenal.rs"]
mod arsenal_tests;
#[cfg(test)]
mod tests;
