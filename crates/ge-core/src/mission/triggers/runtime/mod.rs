//! Trigger runtime core: the world trigger tree pass, inter-trigger message
//! delivery along resolved references, the shared inside-volume test, the base
//! message handler and the reconstructed Generic and CommonBe handlers.
//!
//! These are pure rules. Every external input (the reference point, room and
//! shape gates, sound and hint services, animators and attached items) comes
//! through [`Host`]. An unavailable input stops the operation with a [`Halt`]
//! and keeps the partial state reached so far, in source order. Kinds without a
//! registered [`KindRuntime`] halt rather than being skipped.
//!
//! Nothing here is registered as live gameplay. See `docs/trigger-runtime.md`.
mod base;
mod common_be;
mod flags;
mod generic;
mod graph;
mod host;
mod kinds;
mod message;
mod pass;
mod seed;
mod volume;

pub use common_be::CommonBeRuntime;
pub use flags::{header, property, state};
pub use generic::{GenericRuntime, fade_alpha};
pub use graph::{Graph, Link, Node};
pub use host::{
    AnimatorStart, Applied, AttachedOp, AttachedOutcome, Effects, Environment, HintOutcome, Host,
    ItemHandle, ObjectiveCommand,
};
pub use kinds::{Cx, KindRuntime, Kinds};
pub use message::{Message, Response, code};
pub use pass::{Event, PassReport, Runtime};
pub use seed::{KindSeed, NodeSeed};
pub use volume::{Inside, distance_squared};

use super::TriggerId;

/// Why an operation stopped. The partial state before the stop is retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Halt {
    pub trigger: TriggerId,
    pub reason: Pending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    /// No runtime handler is registered for this kind.
    UnsupportedKind(super::TriggerKind),
    /// A reference targets a row whose constructor is unsupported.
    BlockedLink { ordinal: u32 },
    /// A host input or effect is not available.
    Unavailable(&'static str),
    /// A kind-specific value the seed did not derive (for example radius²).
    NotDerived(&'static str),
}

impl Halt {
    pub(crate) fn unavailable(trigger: TriggerId, what: &'static str) -> Self {
        Self {
            trigger,
            reason: Pending::Unavailable(what),
        }
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
