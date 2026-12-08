//! Pure mission objective registry rules.
//!
//! The native objective owner keeps a key-sorted array of 24-byte rows copied
//! from the objectives spreadsheet. Lookups binary-search the unsigned key;
//! duplicate arrivals keep the first row; state writes are gated by an unsigned
//! per-row difficulty byte. Loading, text display, HUD messages and the
//! triggers or commands that request state changes belong elsewhere.
//!
//! What this module does not establish: which runtime value supplies the
//! difficulty byte (the native comparison reads the low byte of a mission-owner
//! halfword whose link to the menu difficulty is unverified), which command
//! source issues state changes in the Tutorial, and what the second text token
//! means.
mod registry;
mod token;

pub use registry::{
    ACTIVATED_NOTICE_TOKEN, COMPLETED_NOTICE_TOKEN, Command, CommandOutcome, Diagnostic,
    FAILED_NOTICE_TOKEN, LoadOutcome, LoadSource, ObjectiveRecord, ObjectiveRegistry, ObjectiveRow,
    SetOutcome,
};
pub use token::{HINT_PREFIX, OBJECTIVE_PREFIX, typed_token};

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
