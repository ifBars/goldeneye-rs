//! In-game sound events and how shared speakers hear them.
//!
//! Gameplay pushes [`SoundEvent`]s; the host resolves each cue to a sound from
//! the supplied image and plays it. Nothing here reports back to gameplay: an
//! unknown or missing sound is silent, never an error.
//!
//! The hearing rule and the footstep stride are host stand-ins. The original's
//! falloff curve, its split-screen listener rule and its animation-driven
//! footsteps are not reconstructed.
mod events;
mod footsteps;
mod hearing;

pub use events::{Cue, MAX_FRAME_EVENTS, SoundEvent, SoundQueue};
pub use footsteps::Footsteps;
pub use hearing::{Heard, Listener, Range, hear};

#[cfg(test)]
mod tests;
