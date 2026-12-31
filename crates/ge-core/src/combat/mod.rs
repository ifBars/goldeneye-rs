//! Per-player weapon state and shot resolution for the native host.
//!
//! These are stand-ins, not the reconstructed fire (`8014ce10`) and reload
//! (`8014dae0`) routines. Damage falloff and the body-part multipliers follow
//! the original's rules; see `docs/combat.md` for what is authored.
mod accuracy;
mod arsenal;
mod assist_target;
mod pickup;
mod shot;
mod sights;
mod weapon;

pub use accuracy::{Accuracy, Steadiness, scatter};
pub use arsenal::{Arsenal, Gun, GunId, MAX_GUNS, Pickup, SwitchProgress};
pub use assist_target::{NoTarget, assist_target};
pub use pickup::{DROPPED_REACH, Dropped, Ground, Reach, Taken, random_fill, take_placed};
pub use shot::{
    Board, Body, HEAD_DAMAGE, Hit, LIMB_DAMAGE, STAND_IN_BODY, Shot, ShotEnd, nearest_board,
    resolve_shot,
};
pub use sights::{HIP_VIEW_DEGREES, Sights};
pub use weapon::{
    Ammo, Controls, Falloff, FireMode, Handling, STAND_IN_PISTOL, STAND_IN_STEADINESS, StepEvents,
    Weapon, WeaponSpec,
};

#[cfg(test)]
#[path = "tests/accuracy.rs"]
mod accuracy_tests;
#[cfg(test)]
#[path = "tests/arsenal.rs"]
mod arsenal_tests;
#[cfg(test)]
#[path = "tests/assist_target.rs"]
mod assist_target_tests;
#[cfg(test)]
#[path = "tests/sights.rs"]
mod sights_tests;
#[cfg(test)]
mod tests;
