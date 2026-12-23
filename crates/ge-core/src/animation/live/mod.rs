//! Per-frame update of a bound animator: the per-slot list maintenance and
//! transition clock of the animator virtual +18 (`80306c80`, `80320d60`,
//! `80320f30`), and the pose evaluator (`80306d70`) with its layer blend
//! (`80306f20`) and the class output rules (`803346d0`, `803290d0`).
//!
//! Node sampling and node updates belong to the node owners; this module keeps
//! the order, the gates and the blending. It does not know asset files.
mod pose;
mod tick;
pub use pose::{NodePose, SlotState, compose};
pub use tick::{Nodes, tick_slot};

use std::fmt;

/// A reached source branch that has no reconstructed producer. The owner keeps
/// its previous pose instead of substituting one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unreconstructed(pub &'static str);

impl fmt::Display for Unreconstructed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unreconstructed animation branch: {}", self.0)
    }
}
impl std::error::Error for Unreconstructed {}

#[cfg(test)]
mod tests;
