//! Joins the trigger core to the per-kind handlers and the script VM.
//!
//! The handlers and scripts each define their own narrow host. Both are
//! implemented here over the dispatch context, so a delivery made by a handler
//! or a script runs the target synchronously through the same graph. Inputs
//! come from [`super::Services`]. Native work with no result is offered to
//! `Services::perform`; what the host does not perform is returned to the
//! caller as [`PendingRequest`]s.
mod handlers;
mod scripts;

use crate::mission::trigger_handlers::{KindEffect, Occupant, Request};
use crate::mission::trigger_scripts::{Limits, ScriptEffect};
use crate::mission::triggers::TriggerId;

/// Host-chosen bounds for script paths the original leaves unbounded.
pub const DEFAULT_SCRIPT_LIMITS: Limits = Limits {
    immediate_steps: 4096,
    nesting: 8,
};

/// Native work the runtime reached but cannot perform. None of it has been
/// done when it is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingRequest {
    pub trigger: TriggerId,
    pub work: Work,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// A write or call a handler rule names.
    Trigger(Request),
    /// A kind operation whose result no handler reads.
    Kind(KindEffect),
    /// `800273f0`.
    RefreshShape,
    /// `800c6f00(805d1958, token, value, trigger or null)`.
    ResourceNotify {
        token: u32,
        value: u32,
        with_sender: bool,
    },
    /// Occupant flag 0x10.
    MarkOccupant(Occupant),
    /// Text token announced through the local user (`801889f0`).
    Notice(u32),
    Script(ScriptEffect),
    /// Clear the script context lock `r13-0x4a98`.
    ClearContextLock,
}
