//! Services the interpreter needs from the trigger runtime and the world.
//!
//! The vocabulary matches `trigger_handlers::Host` (`Target`, `Message`,
//! `Link`, the 805d1958 resource provider) so one runtime object can
//! implement both traits. Every query may return `None`; the interpreter then
//! stops with [`Pending`] and keeps the writes it already made.

use super::vm::Vm;
use crate::mission::objectives::ObjectiveRegistry;
use crate::mission::trigger_handlers::{Message, Target};

/// Player and profile reads made by trigger opcodes. Each names its native
/// body; the host computes the value the opcode stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptQuery {
    /// Op 0x71 (`80173670`): local player (`8027c020`) byte +0xc54 is
    /// nonzero. A missing player stores 0. Meaning unverified.
    PlayerByteC54,
    /// Op 0x72 (`801736f0`): local player byte +0xd00 is nonzero; a missing
    /// player stores 0. Meaning unverified.
    PlayerByteD00,
    /// Op 0x7f (`80174170`): the player's current weapon (`8014a190(p,-1)`)
    /// is held (`8014c010`) and its type word is `4b000009` or `4b00000e`.
    PlayerHoldsDefaultWeapon,
    /// Op 0xbb (`801752e0`): when byte `805c94a8+0x12e` is set, the word at
    /// `(r13-0x58ec)+0x338`; otherwise `((r13-0x55a8)+4)+0x1740`. Unverified.
    ProfileWord,
}

/// Effects with opaque native bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptEffect {
    /// Op 0x79 (`80173cf0`): clears every player inventory entry except the
    /// three weapon ids of weapon row `4b000009`, then equips that row's
    /// primary weapon unless a type 9/0xe weapon is already held.
    StripToDefaultWeapon,
    /// Op 0x60: empties the list of files to load ahead, which all scripts
    /// share.
    PreloadClear,
    /// Op 0x64: adds a file and the `08xxxxxx` item in it to that list.
    PreloadAdd { file: u32, item: u32 },
    /// Op 0x65: queues everything on the list. The list stays as it is.
    PreloadSend,
    /// Op 0x4f: the trigger's character plays an animation mode (`0900xxxx`).
    /// Without a character this and the next three do nothing.
    CharacterMode(u32),
    /// Op 0x6f: it changes to another animation bank (`5470xxxx`).
    CharacterBank(u32),
    /// Op 0x6b, command 1: it follows a path (`0b00xxxx`). `from` is taken to
    /// be the point it starts at.
    CharacterPath { path: u32, from: u32 },
    /// Op 0x6d: the trigger's character goes to the smart object with this id
    /// (`5270xxxx`).
    CharacterSmartObject(u32),
    /// Op 0xbc: shows an objective's title with "(count/total)". The count is
    /// an ordinary flag the script keeps; the objective itself is unchanged.
    ObjectiveCount { key: u32, count: u32, total: u32 },
}

/// The script system's creation gate, asked when event 0x100 posts
/// (interface at system +0x18, slot +0x0c; system object `805d4ac0`). The
/// native interface body is installed at runtime and is not decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateGate {
    /// The gate returned zero: the creation state runs by its own rule.
    NotHandled,
    /// The gate handled the event and refused it (raw result 0xff).
    Refused,
    /// The gate handled the event and asked for a synchronous run.
    Immediate,
}

/// Bounded diagnostics the native code prints and continues past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptDiagnostic {
    /// A trigger opcode with the native "unhandled" print (`801759f0`).
    UnhandledTriggerOp(u8),
    /// A character command whose key is of another type is ignored.
    WrongKey { op: u8, key: u32 },
}

pub trait ScriptHost {
    /// Synchronous delivery `8027ddd0(805e4ccc, target, msg)`. A delivery can
    /// reach the sending trigger again, so the running VM is lent to the
    /// host, which must leave the same instance in `vm`. `None` stops the
    /// sending script.
    fn deliver(&mut self, vm: &mut Vm, target: Target, msg: Message) -> Option<()>;
    /// Op 0x34: `800c6d10(805d1958, token, 0)`.
    fn resource_query(&mut self, token: u32) -> Option<u32>;
    /// Op 0x35: `800c6f00(805d1958, token, value, trigger)`.
    fn resource_notify(&mut self, token: u32, value: u32);
    /// The retained objective owner (`805d1930`).
    fn objectives(&mut self) -> Option<&mut ObjectiveRegistry>;
    /// The byte the native state setter compares against
    /// (`(805e0590+0x110)+0x2c` low byte; its menu meaning is unverified).
    fn active_difficulty(&mut self) -> Option<u8>;
    /// Notice sink `801889f0(local user, token, 0)`.
    fn notice(&mut self, token: u32);
    fn query(&mut self, query: ScriptQuery) -> Option<u32>;
    fn effect(&mut self, effect: ScriptEffect) -> Option<()>;
    fn create_gate(&mut self) -> Option<CreateGate>;
    /// Whether the global context lock (`r13-0x4a98`) is nonzero.
    fn context_locked(&mut self) -> Option<bool>;
    /// The kill path clears the context lock when the killed thread runs the
    /// state mapped to event 0x101.
    fn clear_context_lock(&mut self);
    /// The script system's per-VM tick hook (interface slot +0x18), called
    /// before any thread runs. Its native body is not decoded.
    fn system_tick(&mut self) -> Option<()>;
    /// Frame time subtracted from timed waits (`r13-0x7130`), as f32 bits.
    fn frame_seconds_bits(&mut self) -> Option<u32>;
    fn diagnostic(&mut self, _diagnostic: ScriptDiagnostic) {}
}

/// Inputs the interpreter could not obtain or a native path it does not
/// model. Writes made before the stop are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// A delivery could not complete.
    Delivery,
    Objectives,
    ActiveDifficulty,
    ResourceProvider(u32),
    Query(ScriptQuery),
    Effect(ScriptEffect),
    CreateGate,
    ContextLock,
    SystemTick,
    FrameTime,
    /// The program counter left the program; the native reads past it.
    ProgramCounter(i64),
    /// A condition-stack access outside the eight modeled entries. Depth
    /// zero reads alias the saved program counter in native memory.
    ConditionStack(u8),
    SwitchStack(u8),
    CallStack(u8),
    /// A stack entry or variable read before any write. The native
    /// allocation does not initialize it.
    Uninitialized,
    /// A state index outside the program's state table.
    StateIndex(u32),
    /// An event beyond the 32 mapped slots.
    EventSlot(u32),
    /// A blocked-state index outside the state table.
    BlockedIndex(u32),
    /// Op 0x29 matched the running thread; the native frees it and keeps
    /// executing freed memory.
    RunningThreadKilled,
    /// A synchronous run exceeded the host's step limit; the native would
    /// not return.
    StepLimit,
    /// Nested posts exceeded the host's depth limit.
    NestingLimit,
    /// A negative wait other than -1 (`801753e0`, not decoded).
    UndecodedWait(i32),
    /// An opcode this module has not reconstructed.
    UndecodedOp(u8),
    /// VM +0xcc is nonzero; its writer and the gated path are not decoded.
    RestrictedStates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    pub missing: Missing,
}

pub(super) fn pending<T>(missing: Missing) -> Result<T, Pending> {
    Err(Pending { missing })
}
