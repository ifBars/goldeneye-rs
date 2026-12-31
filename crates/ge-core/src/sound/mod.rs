//! In-game sound events and how shared speakers hear them.
//!
//! Gameplay pushes [`SoundEvent`]s; the host resolves each cue to a sound from
//! the supplied image and plays it. Nothing here reports back to gameplay: an
//! unknown or missing sound is silent, never an error.
//!
//! The nearest-listener rule, falloff range and layer choices follow the
//! original. The bend of the falloff curve is a close fit, and the footstep
//! stride and the random numbers are host stand-ins.
mod events;
mod footsteps;
mod hearing;
mod program;

pub use events::{Cue, MAX_FRAME_EVENTS, SoundEvent, SoundQueue};
pub use footsteps::Footsteps;
pub use hearing::{Heard, Listener, Range, hear};
pub use program::{Picker, Random, band_level, pitch_ratio, volume_gain};

#[cfg(test)]
mod tests;
