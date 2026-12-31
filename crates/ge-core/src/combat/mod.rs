//! Per-player weapon state and shot resolution for the native host.
//!
//! These are stand-ins, not reconstructed behaviour. The original fire
//! (`8014ce10`) and reload (`8014dae0`) routines have not been read, so every
//! number and timing rule here is authored. See `docs/combat.md`.
mod shot;
mod weapon;

pub use shot::{Body, Hit, STAND_IN_BODY, Shot, ShotEnd, resolve_shot};
pub use weapon::{Ammo, Controls, STAND_IN_PISTOL, StepEvents, Weapon, WeaponSpec};

#[cfg(test)]
mod tests;
