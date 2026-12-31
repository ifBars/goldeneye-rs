//! Player locomotion rules reconstructed from static SJBE52 revision-zero
//! evidence. Pure and unwired: nothing here is registered as live gameplay.
//!
//! Per-frame shape (see docs/player-movement.md):
//! - PlayerNew +0x1c8 converts animator root motion into velocities and
//!   commits them as a physics displacement plus an item rotation
//!   ([`commit::locomotion_stage`]).
//! - The airborne update from PlayerNew +0x16c produces air displacement and
//!   fall distance ([`fall::update`]).
//! - `XItemPhysics_Path` vtable+8 integrates vertical speed with gravity and
//!   moves the item ([`body::PathBody::step`]); its contact pass ends with
//!   [`body::PathBody::finish_contact_pass`].
//!
//! - The contact pass gather, the shape extent, the zone lookup and the
//!   physics manager pass order live in [`contact`].
//!
//! The Euler order-four matrix builder and the root-motion sampler's combine
//! logic live in `animation::rotation` and `animation::root_motion` (including
//! the script node's root virtual 80322e70). The command intake's stick polar
//! step is [`stick::intake`]. The shape/triangle distance kernels remain
//! caller-supplied unknowns.
pub mod barrier;
pub mod body;
pub mod commit;
pub mod contact;
pub mod crouch;
pub mod fall;
pub mod locomotion;
pub mod math;
pub mod stick;
pub mod vault;

#[cfg(test)]
mod tests;
