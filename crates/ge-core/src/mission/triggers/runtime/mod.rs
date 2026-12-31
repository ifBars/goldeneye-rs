//! Trigger runtime core: the world trigger tree pass, inter-trigger message
//! delivery along resolved references, the shared inside-volume test, the base
//! message handler and the reconstructed Generic and CommonBe handlers.
//!
//! The adapter joins it to the per-kind handlers in
//! `mission::trigger_handlers` and runs each trigger's script VM from
//! `mission::trigger_scripts`.
//!
//! These are pure rules. Every external input (the reference point, room and
//! shape gates, sound and hint services, animators and attached items) comes
//! through [`Host`]. An unavailable input stops the operation with a [`Halt`]
//! and keeps the partial state reached so far, in source order. Kinds without a
//! registered [`KindRuntime`] halt rather than being skipped. A host that must
//! keep a level running can opt into [`HaltPolicy::Continue`], which confines a
//! halt to the visit, delivery or script that reached it and reports it.
//!
//! Nothing here is registered as live gameplay. See `docs/trigger-runtime.md`.
mod adapter;
mod base;
mod common_be;
mod creation;
pub(super) mod flags;
mod generic;
mod graph;
mod host;
mod kinds;
mod message;
mod pass;
mod seed;
mod volume;

pub use adapter::{DEFAULT_SCRIPT_LIMITS, PendingRequest, Work};
pub use common_be::CommonBeRuntime;
pub use creation::{Creation, creation_gate, post_creation_event};
pub use flags::{header, property, state};
pub use generic::{GenericRuntime, fade_alpha};
pub use graph::{Graph, Link, Node};
pub use host::{
    AnimatorStart, Applied, AttachedOp, AttachedOutcome, Effects, Environment, HintOutcome, Host,
    ItemHandle, Services,
};
pub use kinds::{Cx, KindRuntime, Kinds, MAX_DELIVERY_DEPTH};
pub use message::{Message, Response, code};
pub use pass::{Event, HaltPolicy, PassReport, Runtime};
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
    /// A per-kind handler lacks an input or reaches an undecoded path.
    Handler(crate::mission::trigger_handlers::Pending),
    /// A trigger script lacks an input or reaches an undecoded path.
    Script(crate::mission::trigger_scripts::Missing),
    /// Nested deliveries exceeded [`MAX_DELIVERY_DEPTH`].
    DeliveryDepth,
    /// A running script was destroyed by its own delivery; the original would
    /// keep executing the freed instance.
    ScriptReplaced,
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
