//! The per-trigger script interpreter (SJBE52 rev 0).
//!
//! A trigger whose mask has bit 26 and a non-negative script index builds a
//! VM on activation (`80023cb0` -> constructor `80171230`). The program is an
//! event-driven state machine:
//!
//! - Events `0xff..=0x11e` map to states through a 32-byte table; events
//!   below 0xff name a state directly ([`program::events`]).
//! - A state whose event runs synchronously executes to END in the VM's
//!   embedded context. Any other state spawns one of sixteen threads.
//! - Each tick (`801714b0` -> `803ad2d0`), every thread runs up to its
//!   budget of instructions (five) unless it waits, yields or ends.
//! - Instructions are 12 bytes: opcode, three operand bytes, two words.
//!   Variables below the program's global count live in the VM; the rest
//!   live in each context's frame block.
//!
//! The rules here are pure. [`ScriptHost`] supplies delivery, the resource
//! provider, the objective registry, player/profile queries and the script
//! system hooks; a missing answer stops with [`Pending`] and keeps earlier
//! writes. Nothing is wired into the mission worker.
//!
//! Native addresses name audited SJBE52 rev 0 entries. Parity with the
//! original is unverified; f32 timer arithmetic runs on the host.
pub mod host;
pub mod ops;
pub mod program;
mod step;
pub mod vm;

pub use host::{
    CreateGate, Missing, Pending, ScriptDiagnostic, ScriptEffect, ScriptHost, ScriptQuery,
};
pub use program::{Instruction, Program, State};
pub use step::{arithmetic, compare, decoded};
pub use vm::{CallFrame, Context, CreateError, Current, Limits, THREAD_SLOTS, Vm, raw};

#[cfg(test)]
mod tests;
