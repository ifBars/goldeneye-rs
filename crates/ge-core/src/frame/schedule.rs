//! Source-ordered frame slots with explicit pending systems.
//!
//! A frame nests four levels: the paced outer frame, the application game
//! frame, the gameplay application state's in-mission update and its world
//! step. Each slot is either bound to a host hook, a literal source no-op, a
//! pure rule owned here, or `Pending` with the reason it is unavailable.
//! Visiting a pending slot never counts as success.
use anyhow::Result;

use super::step::{EngineClocks, StepGlobals};

/// Every slot, in source order within its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    // Outer paced frame.
    OuterServiceA,
    OuterServiceB,
    FrameCounter,
    SuspendGate,
    // Game frame (application virtual dispatch).
    GameNoopA,
    GameNoopB,
    UpdateGate,
    InputPrelude,
    AudioService,
    WorkPump,
    ViewUpdate,
    AppStatePrelude,
    // Gameplay application state.
    GameplayMusic,
    SessionTriggers,
    ResidencyFlag,
    MissionNoopA,
    CountdownTimer,
    MissionNoopB,
    WorldTreePass,
    ItemPreUpdate,
    WorldComponentPass,
    PhysicsScaled,
    PhysicsSecondary,
    PhysicsComponents,
    MissionServiceA,
    MissionServiceB,
    MissionServiceC,
    // World step (gameplay mode only).
    NavigationManager,
    WorldManagerA,
    WorldManagerB,
    SessionLevelManager,
    WorldClockOwner,
    WorldManagerNoop,
    WorldManagerC,
    WorldManagerD,
    ItemHandlerPasses,
    // Remaining in-mission update.
    DeferredDelete,
    MissionServiceD,
    MissionServiceE,
    SoundGroup,
    WorldPostService,
    MissionServiceF,
    MissionServiceG,
    EngineClocks,
    // Game frame tail.
    OtherAppMode,
    GamePostFrame,
    FrameFlag,
    DisabledTail,
    // Outer tail after the game frame.
    OuterPostGame,
    RenderSubmit,
    AppPostFrame,
    Present,
}

impl Slot {
    pub const COUNT: usize = Slot::Present as usize + 1;

    /// Source anchor (callee or call site) for diagnostics and receipts.
    pub fn anchor(self) -> &'static str {
        use Slot::*;
        match self {
            OuterServiceA => "802ab7a0",
            OuterServiceB => "8029dbb0",
            FrameCounter => "802929a0 counter",
            SuspendGate => "engine virtual+a4",
            GameNoopA => "app virtual+78",
            GameNoopB => "app virtual+7c",
            UpdateGate => "802cab88",
            InputPrelude => "app virtual+70 800071e0",
            AudioService => "app virtual+84 8033f2e0",
            WorkPump => "app virtual+80 802debe0",
            ViewUpdate => "app virtual+6c 802cace0",
            AppStatePrelude => "app virtual+88 800074a0",
            GameplayMusic => "80227a00/80227980",
            SessionTriggers => "800082b8",
            ResidencyFlag => "80008304",
            MissionNoopA => "8000832c",
            CountdownTimer => "80008330",
            MissionNoopB => "80008354",
            WorldTreePass => "8027d7f0",
            ItemPreUpdate => "8027e340",
            WorldComponentPass => "8027f230",
            PhysicsScaled => "8027ea48 80364b20",
            PhysicsSecondary => "8032ddd4 80364b20",
            PhysicsComponents => "8032ddd8",
            MissionServiceA => "800b7910",
            MissionServiceB => "801ad880",
            MissionServiceC => "80271ec0",
            NavigationManager => "80187b90",
            WorldManagerA => "8009d150",
            WorldManagerB => "8009e480",
            SessionLevelManager => "8005a340",
            WorldClockOwner => "8004d340",
            WorldManagerNoop => "8027e0a0",
            WorldManagerC => "8009e630",
            WorldManagerD => "8009e890",
            ItemHandlerPasses => "8027e0bc",
            DeferredDelete => "8032dd00",
            MissionServiceD => "800f6120",
            MissionServiceE => "800d4660",
            SoundGroup => "800d0c50",
            WorldPostService => "80280c50",
            MissionServiceF => "80226bc0",
            MissionServiceG => "8022a3b0",
            EngineClocks => "800083f0",
            OtherAppMode => "8056bba0 table",
            GamePostFrame => "app virtual+74 802cad50",
            FrameFlag => "802cac64",
            DisabledTail => "800f6190",
            OuterPostGame => "802b8270",
            RenderSubmit => "renderer virtual+3c",
            AppPostFrame => "app virtual+68 80008b60",
            Present => "802b05e0/802b03c0",
        }
    }

    /// Literal source no-ops. They cannot be bound.
    pub fn is_source_noop(self) -> bool {
        matches!(
            self,
            Slot::GameNoopA
                | Slot::GameNoopB
                | Slot::MissionNoopA
                | Slot::MissionNoopB
                | Slot::WorldManagerNoop
        )
    }

    /// Pure rules executed by the scheduler itself.
    pub fn is_owned_rule(self) -> bool {
        matches!(
            self,
            Slot::FrameCounter
                | Slot::SuspendGate
                | Slot::UpdateGate
                | Slot::FrameFlag
                | Slot::EngineClocks
        )
    }
}

/// A tri-state source predicate. `Unknown` stops the dependent branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Open,
    Closed,
    Unknown,
}

/// The update-enable rule of the game frame (owner bytes +5f/+60, counter +64).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateGate {
    /// Nonzero enables mode-dependent gating.
    pub gating: bool,
    /// Mode word; zero enables, two enables every twelfth frame.
    pub mode: u32,
    pub counter: u32,
}

impl UpdateGate {
    pub const ALWAYS: UpdateGate = UpdateGate {
        gating: false,
        mode: 0,
        counter: 0,
    };

    /// Returns the frame's enable byte.
    pub fn evaluate(&mut self) -> bool {
        if !self.gating {
            return true;
        }
        let mut enabled = self.mode == 0;
        if !enabled && self.mode == 2 {
            let old = self.counter;
            self.counter = old.wrapping_add(1);
            if old > 10 {
                enabled = true;
                self.counter = 0;
            }
        }
        enabled
    }
}

/// Inputs for one dispatched frame. Unknown predicates stay unknown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameInput {
    pub step: StepGlobals,
    /// Suspend predicate; `Open` means not suspended.
    pub suspend: Gate,
    /// Application state word; `None` when not supplied.
    pub app_mode: Option<u32>,
    /// World step suppression mask.
    pub world_mask: u32,
    /// Whether the world owns a physics manager.
    pub physics_manager: Gate,
    /// Secondary physics call gate (manager mode bit clear).
    pub physics_secondary: Gate,
}

pub type Hook<C> = Box<dyn FnMut(&mut C, &FrameInput) -> Result<()>>;

pub enum Binding<C> {
    Hook(Hook<C>),
    /// Only part of the slot is reconstructed: the hook runs and the slot
    /// still records as pending with the reason.
    Partial(Hook<C>, &'static str),
    Pending(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ran,
    SourceNoop,
    Rule,
    Pending(&'static str),
    GateClosed,
    GateUnknown,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub slot: Slot,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingPolicy {
    /// Record pending slots and keep visiting later slots in source order.
    Continue,
    /// Stop the frame at the first pending slot.
    Stop,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trace {
    pub visits: Vec<Visit>,
    pub stopped: bool,
}

impl Trace {
    /// True only when every visited slot ran, was a source no-op or a rule, or
    /// was skipped by a closed gate, and the frame was not stopped.
    pub fn complete(&self) -> bool {
        !self.stopped
            && self.visits.iter().all(|visit| {
                matches!(
                    visit.outcome,
                    Outcome::Ran | Outcome::SourceNoop | Outcome::Rule | Outcome::GateClosed
                )
            })
    }
    pub fn pending(&self) -> impl Iterator<Item = Slot> + '_ {
        self.visits
            .iter()
            .filter(|visit| matches!(visit.outcome, Outcome::Pending(_)))
            .map(|visit| visit.slot)
    }
    pub fn ran(&self) -> impl Iterator<Item = Slot> + '_ {
        self.visits
            .iter()
            .filter(|visit| visit.outcome == Outcome::Ran)
            .map(|visit| visit.slot)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindError {
    SourceNoop(Slot),
    OwnedRule(Slot),
}

/// Pure frame state owned by the scheduler's rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameState {
    pub frames: u32,
    pub update_gate: UpdateGate,
    pub frame_flag: bool,
    pub clocks: EngineClocks,
}

pub struct Scheduler<C> {
    bindings: Vec<Binding<C>>,
    policy: PendingPolicy,
    state: FrameState,
}

const DEFAULT_PENDING: &str = "system not reconstructed";

impl<C> Scheduler<C> {
    pub fn new(policy: PendingPolicy, update_gate: UpdateGate, clocks: EngineClocks) -> Self {
        let bindings = (0..Slot::COUNT)
            .map(|_| Binding::Pending(DEFAULT_PENDING))
            .collect();
        Self {
            bindings,
            policy,
            state: FrameState {
                frames: 0,
                update_gate,
                frame_flag: false,
                clocks,
            },
        }
    }

    pub fn state(&self) -> &FrameState {
        &self.state
    }

    pub fn bind(&mut self, slot: Slot, hook: Hook<C>) -> Result<(), BindError> {
        self.set(slot, Binding::Hook(hook))
    }

    /// Binds the reconstructed part of a slot without counting the slot as run.
    pub fn bind_partial(
        &mut self,
        slot: Slot,
        hook: Hook<C>,
        remaining: &'static str,
    ) -> Result<(), BindError> {
        self.set(slot, Binding::Partial(hook, remaining))
    }

    /// Records why a slot is unavailable, replacing any earlier binding.
    pub fn mark_pending(&mut self, slot: Slot, reason: &'static str) -> Result<(), BindError> {
        self.set(slot, Binding::Pending(reason))
    }

    fn set(&mut self, slot: Slot, binding: Binding<C>) -> Result<(), BindError> {
        if slot.is_source_noop() {
            return Err(BindError::SourceNoop(slot));
        }
        if slot.is_owned_rule() {
            return Err(BindError::OwnedRule(slot));
        }
        self.bindings[slot as usize] = binding;
        Ok(())
    }

    /// Dispatches one due frame. Pacing and the rate setter are the driver's
    /// responsibility before and after this call.
    pub fn run_frame(&mut self, ctx: &mut C, input: &FrameInput) -> Trace {
        let mut run = Run {
            scheduler: self,
            ctx,
            input,
            trace: Trace::default(),
        };
        let _ = run.outer();
        run.trace
    }
}

struct Run<'a, C> {
    scheduler: &'a mut Scheduler<C>,
    ctx: &'a mut C,
    input: &'a FrameInput,
    trace: Trace,
}

/// `Err(())` unwinds the frame after a stop has been recorded.
type Step = Result<(), ()>;

impl<C> Run<'_, C> {
    fn record(&mut self, slot: Slot, outcome: Outcome) {
        self.trace.visits.push(Visit { slot, outcome });
    }

    fn stop(&mut self) -> Step {
        self.trace.stopped = true;
        Err(())
    }

    fn visit(&mut self, slot: Slot) -> Step {
        if slot.is_source_noop() {
            self.record(slot, Outcome::SourceNoop);
            return Ok(());
        }
        match &mut self.scheduler.bindings[slot as usize] {
            Binding::Pending(reason) => {
                let reason = *reason;
                self.record(slot, Outcome::Pending(reason));
                match self.scheduler.policy {
                    PendingPolicy::Continue => Ok(()),
                    PendingPolicy::Stop => self.stop(),
                }
            }
            Binding::Partial(hook, remaining) => {
                let remaining = *remaining;
                match hook(self.ctx, self.input) {
                    Ok(()) => {
                        self.record(slot, Outcome::Pending(remaining));
                        match self.scheduler.policy {
                            PendingPolicy::Continue => Ok(()),
                            PendingPolicy::Stop => self.stop(),
                        }
                    }
                    Err(error) => {
                        self.record(slot, Outcome::Failed(format!("{error:#}")));
                        self.stop()
                    }
                }
            }
            Binding::Hook(hook) => match hook(self.ctx, self.input) {
                Ok(()) => {
                    self.record(slot, Outcome::Ran);
                    Ok(())
                }
                Err(error) => {
                    self.record(slot, Outcome::Failed(format!("{error:#}")));
                    self.stop()
                }
            },
        }
    }

    /// Evaluates a gate; returns whether the dependent branch runs.
    fn gate(&mut self, slot: Slot, gate: Gate) -> Result<bool, ()> {
        match gate {
            Gate::Open => Ok(true),
            Gate::Closed => {
                self.record(slot, Outcome::GateClosed);
                Ok(false)
            }
            Gate::Unknown => {
                self.record(slot, Outcome::GateUnknown);
                self.stop().map(|()| false)
            }
        }
    }

    fn outer(&mut self) -> Step {
        self.visit(Slot::OuterServiceA)?;
        self.visit(Slot::OuterServiceB)?;
        self.scheduler.state.frames = self.scheduler.state.frames.wrapping_add(1);
        self.record(Slot::FrameCounter, Outcome::Rule);
        // Suspend gate: Open means the frame body runs.
        match self.input.suspend {
            Gate::Open => self.record(Slot::SuspendGate, Outcome::Rule),
            Gate::Closed => {
                self.record(Slot::SuspendGate, Outcome::GateClosed);
                return Ok(());
            }
            Gate::Unknown => {
                self.record(Slot::SuspendGate, Outcome::GateUnknown);
                return self.stop();
            }
        }
        self.game_frame()?;
        self.visit(Slot::OuterPostGame)?;
        self.visit(Slot::RenderSubmit)?;
        self.visit(Slot::AppPostFrame)?;
        self.visit(Slot::Present)
    }

    fn game_frame(&mut self) -> Step {
        self.visit(Slot::GameNoopA)?;
        self.visit(Slot::GameNoopB)?;
        let enabled = self.scheduler.state.update_gate.evaluate();
        self.record(Slot::UpdateGate, Outcome::Rule);
        self.visit(Slot::InputPrelude)?;
        self.visit(Slot::AudioService)?;
        self.visit(Slot::WorkPump)?;
        self.visit(Slot::ViewUpdate)?;
        if enabled {
            self.app_state()?;
        }
        self.visit(Slot::GamePostFrame)?;
        self.scheduler.state.frame_flag = true;
        self.record(Slot::FrameFlag, Outcome::Rule);
        if !enabled {
            self.visit(Slot::DisabledTail)?;
        }
        Ok(())
    }

    fn app_state(&mut self) -> Step {
        self.visit(Slot::AppStatePrelude)?;
        match self.input.app_mode {
            Some(0) => {
                self.visit(Slot::GameplayMusic)?;
                self.mission_update()
            }
            Some(_) => {
                self.record(Slot::OtherAppMode, Outcome::Pending("non-gameplay state"));
                match self.scheduler.policy {
                    PendingPolicy::Continue => Ok(()),
                    PendingPolicy::Stop => self.stop(),
                }
            }
            None => {
                self.record(Slot::OtherAppMode, Outcome::GateUnknown);
                self.stop()
            }
        }
    }

    fn mission_update(&mut self) -> Step {
        for slot in [
            Slot::SessionTriggers,
            Slot::ResidencyFlag,
            Slot::MissionNoopA,
            Slot::CountdownTimer,
            Slot::MissionNoopB,
            Slot::WorldTreePass,
            Slot::ItemPreUpdate,
            Slot::WorldComponentPass,
        ] {
            self.visit(slot)?;
        }
        if self.gate(Slot::PhysicsScaled, self.input.physics_manager)? {
            self.visit(Slot::PhysicsScaled)?;
            // The secondary call requires the same manager.
            if self.gate(Slot::PhysicsSecondary, self.input.physics_secondary)? {
                self.visit(Slot::PhysicsSecondary)?;
            }
        }
        for slot in [
            Slot::PhysicsComponents,
            Slot::MissionServiceA,
            Slot::MissionServiceB,
            Slot::MissionServiceC,
        ] {
            self.visit(slot)?;
        }
        // Same application word gates the world step inside the update.
        if self.input.app_mode == Some(0) {
            for slot in [
                Slot::NavigationManager,
                Slot::WorldManagerA,
                Slot::WorldManagerB,
                Slot::SessionLevelManager,
                Slot::WorldClockOwner,
                Slot::WorldManagerNoop,
                Slot::WorldManagerC,
                Slot::WorldManagerD,
                Slot::ItemHandlerPasses,
            ] {
                self.visit(slot)?;
            }
        }
        for slot in [
            Slot::DeferredDelete,
            Slot::MissionServiceD,
            Slot::MissionServiceE,
            Slot::SoundGroup,
            Slot::WorldPostService,
            Slot::MissionServiceF,
            Slot::MissionServiceG,
        ] {
            self.visit(slot)?;
        }
        self.scheduler.state.clocks.advance(&self.input.step);
        self.record(Slot::EngineClocks, Outcome::Rule);
        Ok(())
    }
}
