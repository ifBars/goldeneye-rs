//! Program data the interpreter runs. The host maps each field from the
//! checked asset reader (`ge-assets::mission::trigger_scripts`).

/// Version byte the native constructor (`803aca90`) requires at program +0x30.
pub const PROGRAM_VERSION: u8 = 0x38;
/// Event-to-state slots; slot `i` belongs to event `0xff + i`.
pub const EVENT_SLOTS: usize = 32;
/// The first event number (slot 0).
pub const FIRST_EVENT: u32 = 0xff;

/// Event numbers with a decoded native caller or rule. Names describe the
/// caller, not a verified design intent.
pub mod events {
    /// Posted after creation by the activation hook `80023cb0`.
    pub const MAIN: u32 = 0xff;
    /// Posted by the constructor `80171230`; gated by the script system.
    pub const CREATE: u32 = 0x100;
    /// Posted by the deactivation hook `80023e60` before destruction.
    pub const SUSPEND: u32 = 0x101;
    /// Posted by the base message handler `80023ee0` after it stores the
    /// message in variable 7.
    pub const MESSAGE: u32 = 0x104;
    /// Refused while the context lock (`r13-0x4a98`) or VM +0x137 is set.
    pub const CONTEXT: u32 = 0x105;
    /// Unpauses every thread and unblocks every state.
    pub const RESUME_ALL: u32 = 0x106;
    /// Pauses every thread and blocks every state.
    pub const PAUSE_ALL: u32 = 0x107;
    /// 0x10a..=0x10c always run synchronously.
    pub const IMMEDIATE_FIRST: u32 = 0x10a;
    pub const IMMEDIATE_LAST: u32 = 0x10c;
    /// The state mapped to this event receives a depth-zero END value in
    /// variable 4.
    pub const REACTION: u32 = 0x10c;
}

/// Variable written by the base message handler before [`events::MESSAGE`].
pub const MESSAGE_VARIABLE: u8 = 7;
/// Variable that receives a character's new state before [`events::REACTION`].
pub const STATE_VARIABLE: u8 = 4;
/// Variable receiving a depth-zero END value in the reaction state.
pub const REACTION_RESULT_VARIABLE: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub op: u8,
    pub b1: u8,
    pub b2: u8,
    pub b3: u8,
    pub w4: u32,
    pub w8: u32,
}

impl Instruction {
    pub const fn new(op: u8, b1: u8, b2: u8, b3: u8, w4: u32, w8: u32) -> Self {
        Self {
            op,
            b1,
            b2,
            b3,
            w4,
            w8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// Entry instruction index.
    pub entry: u16,
    /// Nonzero: the state's event runs it synchronously (state +0x0f).
    pub immediate: u8,
    /// Copied into spawned threads (state +0x10, thread +0x70).
    pub thread_flag: u8,
    /// Variables receiving the two CALL arguments (state +0x12/+0x13).
    /// Zero or `0xff` and above means none.
    pub argument_vars: [u8; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub event_states: [u8; EVENT_SLOTS],
    /// Total variable count (program +0x2d).
    pub variable_count: u8,
    /// Variables below this index are program-global (program +0x2e).
    pub global_count: u8,
    pub version: u8,
    pub states: Vec<State>,
    pub instructions: Vec<Instruction>,
}

impl Program {
    /// State mapped to `event` (`None` for events outside the 32 slots).
    pub fn event_state(&self, event: u32) -> Option<u8> {
        let slot = usize::try_from(event.checked_sub(FIRST_EVENT)?).ok()?;
        self.event_states.get(slot).copied()
    }

    /// Words in a thread's frame variable block: the native allocates
    /// `variable_count - global_count + 1` words for every thread.
    pub fn frame_words(&self) -> usize {
        (i32::from(self.variable_count) - i32::from(self.global_count) + 1).max(0) as usize
    }
}
