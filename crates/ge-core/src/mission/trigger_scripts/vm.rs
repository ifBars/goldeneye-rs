//! VM lifecycle: creation, event posting, thread spawn/kill, the per-tick
//! thread scheduler and the per-thread instruction loop.

use super::host::{CreateGate, Missing, Pending, ScriptHost, pending};
use super::program::{MESSAGE_VARIABLE, PROGRAM_VERSION, Program, STATE_VARIABLE, events};
use crate::mission::trigger_handlers::Link;

/// Native thread slots (VM +0xd4..+0x110).
pub const THREAD_SLOTS: usize = 16;
/// Native per-thread instruction budget (VM +0xbc, set by the constructor).
pub const DEFAULT_BUDGET: u8 = 5;
/// Raw step and post results.
pub mod raw {
    /// Step: the program yielded (op 0x0f).
    pub const YIELD: u8 = 0x0f;
    /// Step: END at call depth zero, or op 0x15.
    pub const HALT: u8 = 0x15;
    /// Step: invalid opcode or refused trigger opcode.
    pub const INVALID: u8 = 0xf8;
    /// Thread run: the thread finished and was freed.
    pub const FINISHED: u8 = 0xee;
    /// Post: refused or failed.
    pub const REFUSED: u8 = 0xff;
}

/// Host-chosen bounds for paths the native code leaves unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Instructions one synchronous run may execute.
    pub immediate_steps: usize,
    /// Nested posts (op 0x1a inside synchronous runs).
    pub nesting: usize,
}

/// One saved call frame (6 native bytes at context +0x14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallFrame {
    pub return_pc: u16,
    /// High nibble: condition depth; low nibble: compound flag. `None` when
    /// the compound flag was uninitialized (embedded context).
    pub packed_condition: Option<u8>,
    /// High nibble: switch depth; low nibble: byte +0x6a.
    pub packed_switch: u8,
    pub condition_depth: u8,
}

/// An execution context. Threads and the VM's embedded synchronous context
/// share this layout. `None` marks bytes the native allocation leaves
/// uninitialized.
#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    /// +0x58, the saved program counter.
    pub pc: u16,
    /// +0x04: frames to wait, -1 for a timed wait, other negatives custom.
    pub wait: i32,
    /// +0x08: remaining timed-wait seconds (f32 bits). Only read while
    /// `wait == -1`, which the timed-wait op writes together with it.
    pub timer_bits: u32,
    /// +0x0c: ticks seen by the scheduler.
    pub age: u32,
    /// +0x10: variables from `global_count` upward.
    pub frame: Vec<Option<u32>>,
    pub calls: [Option<CallFrame>; 8],
    /// +0x5a..+0x61.
    pub conditions: [Option<u8>; 8],
    /// +0x62..+0x69: switch variable indices.
    pub switches: [Option<u8>; 8],
    pub byte6a: u8,
    pub condition_depth: u8,
    pub call_depth: u8,
    pub switch_depth: u8,
    pub byte6e: u8,
    /// +0x6f: set while a compound condition is evaluated.
    pub compound: Option<u8>,
    /// +0x70.
    pub thread_flag: u8,
    /// +0x71: the state this context runs.
    pub state: u8,
    /// +0x72: one pauses a thread.
    pub paused: Option<u8>,
    /// +0x73: instructions per tick.
    pub budget: u8,
    /// +0x74.
    pub slot: u8,
    /// +0x76: set by WHILE, cleared by IF and ELSEIF.
    pub in_while: Option<u8>,
    /// +0x77.
    pub byte77: u8,
}

impl Context {
    fn blank(frame_words: usize) -> Self {
        Self {
            pc: 0,
            wait: 0,
            timer_bits: 0,
            age: 0,
            frame: vec![None; frame_words],
            calls: [None; 8],
            conditions: [None; 8],
            switches: [None; 8],
            byte6a: 0,
            condition_depth: 0,
            call_depth: 0,
            switch_depth: 0,
            byte6e: 0,
            compound: None,
            thread_flag: 0,
            state: 0,
            paused: None,
            budget: 0,
            slot: 0,
            in_while: None,
            byte77: 0,
        }
    }
}

/// Which context the native current-context pointer (VM +0x11c) names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Current {
    Immediate,
    Thread(usize),
}

/// Why construction failed (the constructor's failure flag).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateError {
    /// Program +0x30 was not [`PROGRAM_VERSION`].
    Version(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vm {
    pub(super) program: Program,
    /// The owning trigger's eight links (trigger +0xd8/+0xf8).
    pub links: [Link; 8],
    pub(super) globals: Vec<u32>,
    pub(super) immediate: Context,
    pub(super) threads: Vec<Option<Context>>,
    pub(super) thread_count: u32,
    /// VM +0xc9: refuse a second thread for a running state.
    pub single_instance: bool,
    pub(super) blocked: Vec<u8>,
    pub(super) cursor: u8,
    pub budget: u8,
    pub(super) current: Current,
    /// VM +0xcc. No writer is decoded; nonzero stops posts as Pending.
    pub restricted: u8,
    /// VM +0x137: refuses event 0x105 when nonzero.
    pub context_block: u8,
    pub(super) limits: Limits,
    pub(super) nesting: usize,
}

impl Vm {
    /// Constructor `80171230` without its trailing creation post. Globals
    /// start at zero; frame variables stay uninitialized.
    pub fn new(program: Program, links: [Link; 8], limits: Limits) -> Result<Self, CreateError> {
        if program.version != PROGRAM_VERSION {
            return Err(CreateError::Version(program.version));
        }
        let immediate_words = if program.variable_count > program.global_count {
            program.frame_words()
        } else {
            0
        };
        let mut immediate = Context::blank(immediate_words);
        // The base constructor zeroes these embedded-context fields.
        immediate.slot = 0;
        Ok(Self {
            globals: vec![0; usize::from(program.global_count)],
            blocked: vec![0; program.states.len()],
            program,
            links,
            immediate,
            threads: vec![None; THREAD_SLOTS],
            thread_count: 0,
            single_instance: true,
            cursor: 0,
            budget: DEFAULT_BUDGET,
            current: Current::Immediate,
            restricted: 0,
            context_block: 0,
            limits,
            nesting: 0,
        })
    }

    /// An empty instance that stands in while this one is moved out for a
    /// reentrant delivery. It is never run, but it carries the nesting count
    /// the unwinding run still releases if the instance does not come back.
    pub(crate) fn vacant(&self) -> Self {
        let program = Program {
            event_states: [0xff; super::program::EVENT_SLOTS],
            variable_count: 0,
            global_count: 0,
            version: PROGRAM_VERSION,
            states: Vec::new(),
            instructions: Vec::new(),
        };
        let limits = Limits {
            immediate_steps: 0,
            nesting: 0,
        };
        let mut vacant = Self::new(program, [Link::ABSENT; 8], limits).expect("supported version");
        vacant.nesting = self.nesting;
        vacant
    }

    /// Activation hook `80023cb0` after the script lookup: construct, post
    /// 0x100 from the constructor, then post 0xff. A version failure
    /// returns the error; the native prints and destroys the VM. A pending
    /// stop returns the partially activated VM with its earlier writes.
    pub fn activate<H: ScriptHost + ?Sized>(
        program: Program,
        links: [Link; 8],
        limits: Limits,
        host: &mut H,
    ) -> Result<Result<Self, CreateError>, (Box<Self>, Pending)> {
        let mut vm = match Self::new(program, links, limits) {
            Ok(vm) => vm,
            Err(error) => return Ok(Err(error)),
        };
        if let Err(stop) = vm.post(events::CREATE, host) {
            return Err((Box::new(vm), stop));
        }
        if let Err(stop) = vm.post(events::MAIN, host) {
            return Err((Box::new(vm), stop));
        }
        Ok(Ok(vm))
    }

    /// Deactivation hook `80023e60`: post 0x101, then the host drops the VM.
    pub fn suspend<H: ScriptHost + ?Sized>(&mut self, host: &mut H) -> Result<u8, Pending> {
        self.post(events::SUSPEND, host)
    }

    /// Base message handler `80023ee0` for a mask-bit-26 trigger: variable 7
    /// receives the message, then event 0x104 posts.
    pub fn message<H: ScriptHost + ?Sized>(
        &mut self,
        msg: u32,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let current = self.current;
        self.set_var(current, MESSAGE_VARIABLE, msg);
        self.post(events::MESSAGE, host)
    }

    /// An event of the trigger's character. Only [`events::REACTION`] carries
    /// the state it is about; the others leave the variable as it was.
    pub fn character_event<H: ScriptHost + ?Sized>(
        &mut self,
        event: u32,
        word: u32,
        host: &mut H,
    ) -> Result<u8, Pending> {
        if event == events::REACTION {
            let current = self.current;
            self.set_var(current, STATE_VARIABLE, word);
        }
        self.post(event, host)
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    pub fn globals(&self) -> &[u32] {
        &self.globals
    }

    pub fn thread(&self, slot: usize) -> Option<&Context> {
        self.threads.get(slot)?.as_ref()
    }

    pub fn immediate_context(&self) -> &Context {
        &self.immediate
    }

    pub fn thread_count(&self) -> u32 {
        self.thread_count
    }

    pub fn has_threads(&self) -> bool {
        self.threads.iter().any(Option::is_some)
    }

    pub fn blocked(&self) -> &[u8] {
        &self.blocked
    }

    pub(super) fn ctx(&self, c: Current) -> &Context {
        match c {
            Current::Immediate => &self.immediate,
            Current::Thread(slot) => self.threads[slot].as_ref().expect("live thread"),
        }
    }

    pub(super) fn ctx_mut(&mut self, c: Current) -> &mut Context {
        match c {
            Current::Immediate => &mut self.immediate,
            Current::Thread(slot) => self.threads[slot].as_mut().expect("live thread"),
        }
    }

    /// Native variable read: indices above `variable_count - 1` or 0xff
    /// read zero; globals below `global_count`; frame words above.
    pub(super) fn var(&self, c: Current, index: u8) -> Result<u32, Pending> {
        let last = i32::from(self.program.variable_count) - 1;
        if i32::from(index) > last || index == 0xff {
            return Ok(0);
        }
        if index < self.program.global_count {
            return Ok(self.globals[usize::from(index)]);
        }
        let word = usize::from(index - self.program.global_count);
        match self.ctx(c).frame.get(word) {
            Some(Some(value)) => Ok(*value),
            Some(None) => pending(Missing::Uninitialized),
            // The embedded context has no frame block when the program has
            // no frame variables; the native reads zero through null.
            None => Ok(0),
        }
    }

    pub(super) fn set_var(&mut self, c: Current, index: u8, value: u32) {
        let last = i32::from(self.program.variable_count) - 1;
        if i32::from(index) > last || index == 0xff {
            return;
        }
        if index < self.program.global_count {
            self.globals[usize::from(index)] = value;
            return;
        }
        let word = usize::from(index - self.program.global_count);
        if let Some(slot) = self.ctx_mut(c).frame.get_mut(word) {
            *slot = Some(value);
        }
    }

    /// Event post `803acee0`. Returns the raw result: 0xff refused, 0 for a
    /// synchronous run, otherwise the new thread's slot plus one.
    pub fn post<H: ScriptHost + ?Sized>(
        &mut self,
        event: u32,
        host: &mut H,
    ) -> Result<u8, Pending> {
        if self.restricted != 0 {
            return pending(Missing::RestrictedStates);
        }
        let mut context_event = false;
        let mut immediate = false;
        let mut gate_flag = 0u8;
        let state: u32 = if event > 0xfe {
            if event == events::CREATE {
                match host.create_gate().ok_or(Pending {
                    missing: Missing::CreateGate,
                })? {
                    CreateGate::NotHandled => {}
                    CreateGate::Refused => return Ok(raw::REFUSED),
                    CreateGate::Immediate => {
                        immediate = true;
                        gate_flag = 1;
                    }
                }
            } else if event == events::CONTEXT {
                context_event = true;
            } else if (events::IMMEDIATE_FIRST..=events::IMMEDIATE_LAST).contains(&event) {
                immediate = true;
            }
            let mapped = self.program.event_state(event).ok_or(Pending {
                missing: Missing::EventSlot(event),
            })?;
            if event == events::RESUME_ALL || event == events::PAUSE_ALL {
                if mapped == 0xff {
                    return Ok(raw::REFUSED);
                }
                let value = u8::from(event == events::PAUSE_ALL);
                for thread in self.threads.iter_mut().flatten() {
                    thread.paused = Some(value);
                }
                self.blocked.fill(value);
            }
            u32::from(mapped)
        } else {
            event
        };
        let state_count = self.program.states.len() as u32;
        if state >= state_count {
            return Ok(raw::REFUSED);
        }
        let index = state as usize;
        if self.blocked[index] != 0 {
            return Ok(raw::REFUSED);
        }
        if context_event {
            let locked = host.context_locked().ok_or(Pending {
                missing: Missing::ContextLock,
            })?;
            if self.context_block != 0 || locked {
                return Ok(raw::REFUSED);
            }
        }
        let record = self.program.states[index];
        if record.immediate != 0 || immediate {
            self.immediate.state = state as u8;
            self.immediate.byte77 = gate_flag;
            self.run_immediate(record.entry, host)?;
            return Ok(0);
        }
        match self.spawn(record.entry, state as u8) {
            0 | raw::REFUSED => Ok(raw::REFUSED),
            number => {
                let budget = self.budget;
                if let Some(thread) = self.threads[usize::from(number - 1)].as_mut() {
                    thread.budget = budget;
                }
                Ok(number)
            }
        }
    }

    /// Thread spawn `803ad500`: 0 when all slots are used, 0xff when the
    /// state already runs, otherwise slot plus one.
    fn spawn(&mut self, entry: u16, state: u8) -> u8 {
        if self.thread_count >= THREAD_SLOTS as u32 {
            return 0;
        }
        if self.single_instance && self.threads.iter().flatten().any(|t| t.state == state) {
            return raw::REFUSED;
        }
        let Some(slot) = self.threads.iter().position(Option::is_none) else {
            return 0;
        };
        self.thread_count += 1;
        let mut thread = Context::blank(self.program.frame_words());
        thread.thread_flag = self.program.states[usize::from(state)].thread_flag;
        thread.compound = Some(0);
        thread.paused = Some(0);
        thread.pc = entry;
        thread.state = state;
        thread.budget = self.budget;
        thread.slot = slot as u8;
        self.threads[slot] = Some(thread);
        slot as u8 + 1
    }

    /// Thread kill `803ad760`.
    pub(super) fn kill<H: ScriptHost + ?Sized>(&mut self, slot: usize, host: &mut H) {
        let Some(thread) = self.threads[slot].take() else {
            return;
        };
        if self.program.event_state(events::SUSPEND) == Some(thread.state) {
            host.clear_context_lock();
        }
        self.thread_count = self.thread_count.wrapping_sub(1);
    }

    /// Synchronous run `803b0b90` in the embedded context.
    fn run_immediate<H: ScriptHost + ?Sized>(
        &mut self,
        entry: u16,
        host: &mut H,
    ) -> Result<(), Pending> {
        if self.nesting >= self.limits.nesting {
            return pending(Missing::NestingLimit);
        }
        self.nesting += 1;
        let result = self.run_immediate_inner(entry, host);
        self.nesting -= 1;
        result
    }

    fn run_immediate_inner<H: ScriptHost + ?Sized>(
        &mut self,
        entry: u16,
        host: &mut H,
    ) -> Result<(), Pending> {
        let ctx = &mut self.immediate;
        ctx.byte6a = 0;
        ctx.condition_depth = 0;
        ctx.call_depth = 0;
        ctx.switch_depth = 0;
        ctx.byte6e = 0;
        let mut pc = i32::from(entry);
        for _ in 0..self.limits.immediate_steps {
            self.current = Current::Immediate;
            let result = self.step(Current::Immediate, &mut pc, host)?;
            if result == raw::HALT || result == raw::INVALID {
                return Ok(());
            }
        }
        pending(Missing::StepLimit)
    }

    /// Per-tick scheduler `803ad2d0`. Returns the slot of a thread that
    /// finished this call; the next call resumes after it (native cursor).
    /// The trigger runtime calls this once per tick for an active trigger
    /// whose VM has a thread (`801714b0`).
    pub fn tick<H: ScriptHost + ?Sized>(&mut self, host: &mut H) -> Result<Option<usize>, Pending> {
        host.system_tick().ok_or(Pending {
            missing: Missing::SystemTick,
        })?;
        let start = usize::from(self.cursor);
        for slot in start..THREAD_SLOTS {
            let Some(wait) = self.threads[slot].as_ref().map(|t| t.wait) else {
                continue;
            };
            if wait == -1 {
                self.current = Current::Thread(slot);
                let seconds = f32::from_bits(host.frame_seconds_bits().ok_or(Pending {
                    missing: Missing::FrameTime,
                })?);
                let thread = self.threads[slot].as_mut().expect("live thread");
                let timer = f32::from_bits(thread.timer_bits) - seconds;
                thread.timer_bits = timer.to_bits();
                if timer <= 0.0 {
                    thread.wait = 0;
                }
            } else if self.run_thread(slot, host)? == raw::FINISHED {
                self.cursor = slot as u8 + 1;
                return Ok(Some(slot));
            }
            if let Current::Thread(current) = self.current
                && let Some(thread) = self.threads[current].as_mut()
            {
                thread.age = thread.age.wrapping_add(1);
            }
        }
        self.cursor = 0;
        Ok(None)
    }

    /// Thread run `80175690`.
    fn run_thread<H: ScriptHost + ?Sized>(
        &mut self,
        slot: usize,
        host: &mut H,
    ) -> Result<u8, Pending> {
        let c = Current::Thread(slot);
        self.current = c;
        let thread = self.ctx_mut(c);
        let mut pc = i32::from(thread.pc);
        if thread.wait > 0 {
            thread.wait -= 1;
            return Ok(0);
        }
        if thread.wait < 0 {
            return pending(Missing::UndecodedWait(thread.wait));
        }
        if thread.paused == Some(1) {
            return Ok(0);
        }
        let mut budget = thread.budget as i8;
        let result = loop {
            let result = self.step(c, &mut pc, host)?;
            if result == raw::YIELD {
                break result;
            }
            let Some(thread) = self.threads[slot].as_ref() else {
                break result;
            };
            if thread.wait != 0 {
                break result;
            }
            if thread.compound == Some(0) {
                budget = budget.wrapping_sub(1);
            }
            if result == raw::HALT || result == raw::INVALID || budget == 0 {
                break result;
            }
        };
        if result == raw::HALT {
            self.kill(slot, host);
            return Ok(raw::FINISHED);
        }
        if let Some(thread) = self.threads[slot].as_mut() {
            thread.pc = pc as u16;
        }
        Ok(0)
    }
}
