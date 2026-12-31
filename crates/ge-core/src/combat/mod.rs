//! Per-player weapon state and shot resolution for the native host.
//!
//! These are stand-ins, not the reconstructed fire (`8014ce10`) and reload
//! (`8014dae0`) routines. Damage falloff and the body-part multipliers follow
//! the original's rules; see `docs/combat.md` for what is authored.
mod accuracy;
mod arsenal;
mod assist_target;
mod grenade;
mod melee;
mod pellets;
mod perks;
mod pickup;
mod rocket;
mod shot;
mod sights;
mod weapon;

pub use accuracy::{Accuracy, Steadiness, scatter};
pub use arsenal::{Arsenal, Gun, GunId, MAX_GUNS, Pickup, SwitchProgress};
pub use assist_target::{NoTarget, assist_target};
pub use grenade::{
    BLAST_REACH, Contact, FRAG_FULL, Frag, Grenades, ROCKET_FULL, Toss, blast_damage,
};
pub use melee::{MELEE_DAMAGE, Melee, in_melee_reach};
pub use pellets::{Pellets, Spray};
pub use perks::{Cause, Perks};
pub use pickup::{DROPPED_REACH, Dropped, Ground, Reach, Taken, random_fill, take_placed};
pub use rocket::{Flight, Rocket, RocketStep};
pub use shot::{
    Board, Body, HEAD_DAMAGE, Hit, LIMB_DAMAGE, Part, STAND_IN_BODY, Shot, ShotEnd, nearest_board,
    resolve_shot,
};
pub use sights::{HIP_VIEW_DEGREES, Sights};
pub use weapon::{
    Ammo, Controls, Falloff, FireMode, Handling, STAND_IN_PISTOL, STAND_IN_STEADINESS, Shells,
    StepEvents, Weapon, WeaponSpec,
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
#[path = "tests/grenade.rs"]
mod grenade_tests;
#[cfg(test)]
#[path = "tests/melee.rs"]
mod melee_tests;
#[cfg(test)]
#[path = "tests/pellets.rs"]
mod pellets_tests;
#[cfg(test)]
#[path = "tests/perks.rs"]
mod perks_tests;
#[cfg(test)]
#[path = "tests/rocket.rs"]
mod rocket_tests;
#[cfg(test)]
#[path = "tests/sights.rs"]
mod sights_tests;
#[cfg(test)]
mod tests;
