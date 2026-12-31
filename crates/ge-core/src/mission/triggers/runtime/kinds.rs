//! Per-kind runtime handlers (the original's update, poll, message and exit
//! virtual slots) and the shared dispatch context.

use super::{
    AnimatorStart, Applied, AttachedOp, AttachedOutcome, Event, Graph, Halt, HaltPolicy, Host,
    Link, Message, Pending, PendingRequest, Response, Work, flags,
};
use crate::mission::trigger_handlers::{LevelChange, Request};
use crate::mission::trigger_scripts::{CreateError, Limits, Program, Vm, program::events};
use crate::mission::triggers::{AnimatorId, AnimatorRequest, TriggerId, TriggerKind};

/// Host-chosen bound on nested deliveries; the original has none.
pub const MAX_DELIVERY_DEPTH: usize = 32;

/// Implement this to give a trigger kind runtime behavior. Methods run with the
/// trigger's identity; the shared context offers the base handler, the inside
/// test, the common exit and message delivery.
pub trait KindRuntime {
    /// Update while active (original slot +0x14).
    fn active_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt>;
    /// Update while inactive (original slot +0x18).
    fn inactive_update(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<Response, Halt>;
    /// Message handler (original slot +0x1c).
    fn message(&self, cx: &mut Cx<'_>, id: TriggerId, message: Message) -> Result<Response, Halt>;
    /// Exit (original slot +0x20).
    fn exit(&self, cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt>;
}

/// Registered handlers by kind. Unregistered kinds halt when reached.
#[derive(Default)]
pub struct Kinds {
    entries: Vec<(TriggerKind, Box<dyn KindRuntime>)>,
}

impl Kinds {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Handlers reconstructed by the trigger core: Generic, Object96 and CommonBe.
    pub fn reconstructed() -> Self {
        let mut kinds = Self::empty();
        kinds
            .register(
                TriggerKind::Generic,
                Box::new(super::GenericRuntime::default()),
            )
            .expect("fresh registry");
        kinds
            .register(
                TriggerKind::Object96,
                Box::new(super::GenericRuntime { object: true }),
            )
            .expect("fresh registry");
        kinds
            .register(TriggerKind::CommonBe, Box::new(super::CommonBeRuntime))
            .expect("fresh registry");
        kinds
    }

    pub fn register(
        &mut self,
        kind: TriggerKind,
        runtime: Box<dyn KindRuntime>,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.lookup(kind).is_none(),
            "trigger kind runtime is already registered"
        );
        self.entries.push((kind, runtime));
        Ok(())
    }

    pub fn supports(&self, kind: TriggerKind) -> bool {
        self.lookup(kind).is_some()
    }

    fn lookup(&self, kind: TriggerKind) -> Option<&dyn KindRuntime> {
        self.entries
            .iter()
            .find(|(registered, _)| *registered == kind)
            .map(|(_, runtime)| runtime.as_ref())
    }
}

/// Dispatch context shared by the pass, message delivery and kind handlers.
pub struct Cx<'a> {
    pub(super) graph: &'a mut Graph,
    pub(super) host: &'a mut dyn Host,
    pub(super) kinds: &'a Kinds,
    pub(super) events: &'a mut Vec<Event>,
    pub(super) event_limit: usize,
    pub(super) events_dropped: &'a mut usize,
    pub(super) requests: &'a mut Vec<PendingRequest>,
    pub(super) level_change: &'a mut Option<LevelChange>,
    pub(super) script_limits: Limits,
    pub(super) halt_policy: HaltPolicy,
    pub(super) stalls: &'a mut Vec<Halt>,
    pub(super) stalls_dropped: &'a mut usize,
    pub(super) depth: usize,
}

impl<'a> Cx<'a> {
    pub fn graph(&self) -> &Graph {
        self.graph
    }

    pub fn host(&mut self) -> &mut dyn Host {
        self.host
    }

    pub(super) fn record(&mut self, event: Event) {
        if self.events.len() < self.event_limit {
            self.events.push(event);
        } else {
            *self.events_dropped += 1;
        }
    }

    /// Ends a halt here under [`HaltPolicy::Continue`], keeping it as a stall.
    pub(super) fn confine(&mut self, result: Result<(), Halt>) -> Result<(), Halt> {
        match result {
            Err(halt) if self.halt_policy == HaltPolicy::Continue => {
                if self.stalls.len() < super::pass::STALL_LIMIT {
                    self.stalls.push(halt);
                } else {
                    *self.stalls_dropped += 1;
                }
                Ok(())
            }
            other => other,
        }
    }

    /// [`Self::confine`] for a step inside a delivery chain. The delivery bound
    /// unwinds the whole chain: confining it at each level would retry the
    /// remaining links of every trigger in a message cycle.
    pub(super) fn confine_step(&mut self, result: Result<(), Halt>) -> Result<(), Halt> {
        match result {
            Err(halt) if halt.reason == Pending::DeliveryDepth => Err(halt),
            other => self.confine(other),
        }
    }

    /// Has the host perform `work`, or reports it as pending.
    pub(super) fn issue(&mut self, trigger: TriggerId, work: Work) {
        if matches!(work, Work::Trigger(Request::LevelChange(_)))
            || self.host.perform(trigger, work) == Applied::Unavailable
        {
            self.requests.push(PendingRequest { trigger, work });
        }
    }

    fn runtime(&self, id: TriggerId) -> Result<&'a dyn KindRuntime, Halt> {
        let kind = self.graph.node(id).kind;
        let kinds: &'a Kinds = self.kinds;
        kinds.lookup(kind).ok_or(Halt {
            trigger: id,
            reason: Pending::UnsupportedKind(kind),
        })
    }

    pub(super) fn active_update(&mut self, id: TriggerId) -> Result<Response, Halt> {
        let runtime = self.runtime(id)?;
        runtime.active_update(self, id)
    }

    pub(super) fn inactive_update(&mut self, id: TriggerId) -> Result<Response, Halt> {
        let runtime = self.runtime(id)?;
        runtime.inactive_update(self, id)
    }

    pub(super) fn handle_message(
        &mut self,
        id: TriggerId,
        message: Message,
    ) -> Result<Response, Halt> {
        let runtime = self.runtime(id)?;
        runtime.message(self, id, message)
    }

    /// Runs a kind's exit slot.
    pub fn exit(&mut self, id: TriggerId) -> Result<(), Halt> {
        let runtime = self.runtime(id)?;
        runtime.exit(self, id)
    }

    pub(super) fn state(&self, id: TriggerId) -> u32 {
        self.graph.node(id).state
    }

    pub(super) fn set_state(&mut self, id: TriggerId, state: u32) {
        self.graph.node_mut(id).state = state;
    }

    /// Applies a message or own-update result to a trigger's activation.
    /// `Kill` is handled by the caller for own updates only.
    pub(super) fn apply_activation(
        &mut self,
        id: TriggerId,
        response: Response,
    ) -> Result<(), Halt> {
        let state = self.state(id);
        match response {
            Response::Activate if state & (flags::state::ACTIVE | flags::state::DEAD) == 0 => {
                let mut next = state;
                if self.graph.node(id).header & flags::header::SEND_ON_ACTIVATE != 0 {
                    next |= flags::state::SEND_PENDING;
                }
                self.set_state(id, next | flags::state::ACTIVE);
                self.record(Event::Activated(id));
                self.activation_hook(id)
            }
            Response::Deactivate if state & 3 == flags::state::ACTIVE => {
                self.set_state(id, state & !flags::state::ACTIVE);
                self.record(Event::Deactivated(id));
                self.deactivation_hook(id)
            }
            _ => Ok(()),
        }
    }

    /// Delivers one message to a link target, applying its result. Dead and
    /// null targets are skipped.
    pub fn deliver(&mut self, from: TriggerId, link: Link, message: Message) -> Result<(), Halt> {
        let delivered = self.deliver_own(from, link, message);
        self.confine_step(delivered)
    }

    fn deliver_own(&mut self, from: TriggerId, link: Link, message: Message) -> Result<(), Halt> {
        let target = match link {
            Link::Null => return Ok(()),
            Link::Blocked { ordinal } => {
                return Err(Halt {
                    trigger: from,
                    reason: Pending::BlockedLink { ordinal },
                });
            }
            Link::Trigger(target) => target,
        };
        if self.state(target) & flags::state::DEAD != 0 {
            return Ok(());
        }
        if self.depth >= MAX_DELIVERY_DEPTH {
            return Err(Halt {
                trigger: target,
                reason: Pending::DeliveryDepth,
            });
        }
        self.depth += 1;
        let response = self.handle_message(target, message);
        self.depth -= 1;
        let response = response?;
        self.record(Event::Delivered {
            from,
            to: target,
            message,
            response,
        });
        self.apply_activation(target, response)
    }

    /// Animator start on activation. Without the animator property bit the
    /// handle is dropped without a destroy call; a negative index keeps it.
    pub(super) fn activation_hook(&mut self, id: TriggerId) -> Result<(), Halt> {
        let node = self.graph.node(id);
        if node.property_mask & flags::property::ANIMATOR == 0 {
            self.graph.node_mut(id).animator = None;
            return Ok(());
        }
        if node.animator_index_raw < 0 {
            return Ok(());
        }
        let request = AnimatorRequest {
            trigger: id,
            kind: node.kind,
            map: node.map,
            zone: node.zone,
            ordinal: node.ordinal,
            index: node.animator_index_raw,
            position_bits: node.position_bits,
        };
        // The map lookup precedes the release; a lookup miss keeps the old one.
        let start = self.host.start_animator(request);
        match start {
            AnimatorStart::Unavailable => Err(Halt::unavailable(id, "trigger animator start")),
            AnimatorStart::MapDataMissing => Ok(()),
            AnimatorStart::Created(animator) => {
                self.release_instance(id)?;
                self.graph.node_mut(id).animator = Some(animator);
                self.applied(
                    id,
                    |host| host.animator_signal(animator, 0xff),
                    "animator signal",
                )
            }
            AnimatorStart::CreateFailed => self.release_instance(id),
            AnimatorStart::Script {
                id: instance,
                program,
            } => {
                self.release_instance(id)?;
                self.start_script(id, instance, Program::clone(&program))
            }
        }
    }

    pub(super) fn run_creation_event(
        &mut self,
        id: TriggerId,
        program: Program,
    ) -> Result<(), Halt> {
        let links = self.script_links(id);
        match Vm::new(program, links, self.script_limits) {
            Err(CreateError::Version(version)) => {
                self.record(Event::ScriptRejected {
                    trigger: id,
                    version,
                });
                Ok(())
            }
            Ok(vm) => {
                let node = self.graph.node_mut(id);
                node.script = Some(Box::new(vm));
                node.script_halted = false;
                self.run_script(id, |vm, host| vm.post(events::CREATE, host).map(drop))
            }
        }
    }

    pub(super) fn adopt_script(&mut self, id: TriggerId, script: Box<Vm>) -> Result<(), Halt> {
        let node = self.graph.node_mut(id);
        if node.state & flags::state::ACTIVE == 0
            || node.property_mask & flags::property::ANIMATOR == 0
        {
            return Ok(());
        }
        node.script = Some(script);
        node.script_halted = false;
        self.run_script(id, |vm, host| vm.post(events::MAIN, host).map(drop))
    }

    /// Releases the owned instance without posting anything to it.
    fn release_instance(&mut self, id: TriggerId) -> Result<(), Halt> {
        let node = self.graph.node_mut(id);
        if node.script.take().is_none()
            && let Some(old) = node.animator
        {
            self.applied(id, |host| host.destroy_animator(old), "animator destroy")?;
        }
        self.graph.node_mut(id).animator = None;
        Ok(())
    }

    /// Constructs the VM with its creation post, then posts the main event
    /// (`80171230` followed by `80023cb0`).
    fn start_script(
        &mut self,
        id: TriggerId,
        instance: AnimatorId,
        program: Program,
    ) -> Result<(), Halt> {
        let links = self.script_links(id);
        match Vm::new(program, links, self.script_limits) {
            Err(CreateError::Version(version)) => {
                self.record(Event::ScriptRejected {
                    trigger: id,
                    version,
                });
                Ok(())
            }
            Ok(vm) => {
                let node = self.graph.node_mut(id);
                node.animator = Some(instance);
                node.script = Some(Box::new(vm));
                node.script_halted = false;
                self.run_script(id, |vm, host| vm.post(events::CREATE, host).map(drop))?;
                // The creation run can deactivate its own trigger.
                if self.graph.node(id).animator != Some(instance) {
                    return Ok(());
                }
                self.run_script(id, |vm, host| vm.post(events::MAIN, host).map(drop))
            }
        }
    }

    pub(super) fn deactivation_hook(&mut self, id: TriggerId) -> Result<(), Halt> {
        if self.graph.node(id).script.is_some() {
            let instance = self.graph.node(id).animator;
            self.run_script(id, |vm, host| vm.suspend(host).map(drop))?;
            if self.graph.node(id).animator == instance {
                let node = self.graph.node_mut(id);
                node.script = None;
                node.animator = None;
            }
        } else if let Some(animator) = self.graph.node(id).animator {
            self.applied(
                id,
                |host| host.animator_signal(animator, 0x101),
                "animator signal",
            )?;
            self.applied(
                id,
                |host| host.destroy_animator(animator),
                "animator destroy",
            )?;
            self.graph.node_mut(id).animator = None;
        }
        Ok(())
    }

    pub(super) fn applied(
        &mut self,
        id: TriggerId,
        call: impl FnOnce(&mut dyn Host) -> Applied,
        what: &'static str,
    ) -> Result<(), Halt> {
        match call(self.host) {
            Applied::Done => Ok(()),
            Applied::Unavailable => Err(Halt::unavailable(id, what)),
        }
    }

    pub(super) fn attached_op(
        &mut self,
        id: TriggerId,
        op: AttachedOp,
    ) -> Result<AttachedOutcome, Halt> {
        let item = self.graph.node(id).attached;
        match self.host.attached(id, item, op) {
            AttachedOutcome::Unavailable => Err(Halt::unavailable(id, "attached item")),
            outcome => Ok(outcome),
        }
    }

    /// The first half of the common exit (`80025950`).
    pub(super) fn exit_children(&mut self, id: TriggerId) -> Result<(), Halt> {
        if self.graph.node(id).attached.is_some() {
            self.attached_op(id, AttachedOp::Detach)?;
        }
        let children = self.graph.node(id).children.clone();
        for child in children {
            if self.state(child) & flags::state::ACTIVE != 0 {
                self.exit(child)?;
                let state = self.state(child);
                self.set_state(child, state & !flags::state::ACTIVE);
            }
        }
        Ok(())
    }

    /// Common exit: detach the attached item, exit every active child (without
    /// a deactivation hook) in list order, then release the item.
    pub fn common_exit(&mut self, id: TriggerId) -> Result<(), Halt> {
        self.exit_children(id)?;
        if self.graph.node(id).attached.is_some() {
            self.attached_op(id, AttachedOp::Release)?;
            self.graph.node_mut(id).attached = None;
        }
        Ok(())
    }
}
