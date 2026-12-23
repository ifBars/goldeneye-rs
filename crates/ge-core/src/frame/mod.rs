//! In-mission frame clock and scheduling rules.
//!
//! The source paces frames against a host tick source, runs at most one game
//! frame per due deadline and adapts its update rate by one hertz per frame
//! between configured limits. Each frame's seconds step is `1 / rate`; there is
//! no fixed-step accumulator and no catch-up multi-stepping.
//!
//! This module is pure: ticks are supplied by the host, never read here. The
//! schedule names every source slot in order. Systems that are not
//! reconstructed stay explicit `Pending` slots, and visiting one makes the frame
//! incomplete rather than silently successful. Nothing here is registered as
//! live gameplay.
pub mod driver;
pub mod item_passes;
pub mod pacing;
pub mod schedule;
pub mod source_map;
pub mod step;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
