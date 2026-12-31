//! The world trigger tree pass and the external message entry points.

use super::{
    Cx, DEFAULT_SCRIPT_LIMITS, Graph, Halt, Host, ItemHandle, Kinds, Message, Pending,
    PendingRequest, Response, flags,
};
use crate::mission::trigger_handlers::LevelChange;
use crate::mission::trigger_scripts::{Limits, ScriptDiagnostic, Vm};
use crate::mission::triggers::TriggerId;

/// Bound on events retained per operation; later events are counted only.
pub const EVENT_LIMIT: usize = 4096;
/// Bound on confined halts retained per operation; later ones are counted only.
pub const STALL_LIMIT: usize = 256;

/// What a missing input does to the rest of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HaltPolicy {
    /// The first halt ends the operation.
    #[default]
    Stop,
    /// A halt ends only the innermost trigger visit, message delivery or
    /// script run that reached it, and is listed in [`PassReport::stalls`].
    /// Its trigger makes no transition from that step, and a halted script is
    /// never resumed. This is a host adaptation: everything after a stall may
    /// differ from the original.
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// An own update ran with this result (active selects the +0x14 slot).
    Updated {
        trigger: TriggerId,
        active: bool,
        response: Response,
    },
    Delivered {
        from: TriggerId,
        to: TriggerId,
        message: Message,
        response: Response,
    },
    Activated(TriggerId),
    Deactivated(TriggerId),
    Killed(TriggerId),
    /// A script program failed the constructor's version test.
    ScriptRejected {
        trigger: TriggerId,
        version: u8,
    },
    ScriptDiagnostic {
        trigger: TriggerId,
        diagnostic: ScriptDiagnostic,
    },
    /// A sequence command named no bound recipient.
    SequenceIgnored(TriggerId),
}

/// Result of one operation. A halted operation keeps every state change made
/// before the halt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PassReport {
    pub events: Vec<Event>,
    pub events_dropped: usize,
    /// Work the host did not perform through `Services::perform`, in issue
    /// order, including what was issued before a halt. None of it has happened.
    pub requests: Vec<PendingRequest>,
    pub halted: Option<Halt>,
    /// Halts confined by [`HaltPolicy::Continue`], in the order reached.
    pub stalls: Vec<Halt>,
    pub stalls_dropped: usize,
}

impl PassReport {
    /// Every reached rule had its inputs.
    pub fn complete(&self) -> bool {
        self.halted.is_none() && self.stalls.is_empty() && self.stalls_dropped == 0
    }
}

/// Owns the trigger graph, its registered kind handlers and the pending level.
pub struct Runtime {
    graph: Graph,
    kinds: Kinds,
    script_limits: Limits,
    halt_policy: HaltPolicy,
    level_change: Option<LevelChange>,
}

impl Runtime {
    pub fn new(graph: Graph, kinds: Kinds) -> Self {
        Self {
            graph,
            kinds,
            script_limits: DEFAULT_SCRIPT_LIMITS,
            halt_policy: HaltPolicy::default(),
            level_change: None,
        }
    }

    pub fn set_script_limits(&mut self, limits: Limits) {
        self.script_limits = limits;
    }

    pub fn set_halt_policy(&mut self, policy: HaltPolicy) {
        self.halt_policy = policy;
    }

    /// The level a trigger asked for and the application has not taken yet.
    pub fn pending_level_change(&self) -> Option<LevelChange> {
        self.level_change
    }

    /// The application update's consumption of the pending level
    /// (`800092f0`).
    pub fn take_level_change(&mut self) -> Option<LevelChange> {
        self.level_change.take()
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn kinds(&self) -> &Kinds {
        &self.kinds
    }

    fn run(
        &mut self,
        host: &mut dyn Host,
        body: impl FnOnce(&mut Cx<'_>) -> Result<(), Halt>,
    ) -> PassReport {
        let mut events = Vec::new();
        let mut dropped = 0usize;
        let mut requests = Vec::new();
        let mut stalls = Vec::new();
        let mut stalls_dropped = 0usize;
        let halted = {
            let mut cx = Cx {
                graph: &mut self.graph,
                host,
                kinds: &self.kinds,
                events: &mut events,
                event_limit: EVENT_LIMIT,
                events_dropped: &mut dropped,
                requests: &mut requests,
                level_change: &mut self.level_change,
                script_limits: self.script_limits,
                halt_policy: self.halt_policy,
                stalls: &mut stalls,
                stalls_dropped: &mut stalls_dropped,
                depth: 0,
            };
            body(&mut cx).err()
        };
        PassReport {
            events,
            events_dropped: dropped,
            requests,
            halted,
            stalls,
            stalls_dropped,
        }
    }

    /// The trigger part of the world tree pass: visit every unparented trigger
    /// in registration order, then tick the script VM of every active trigger
    /// with a live thread (the trailing `801714b0` call). A halted visit skips
    /// the ticks. The pass's world countdown timer is not a trigger rule and
    /// is not performed here.
    pub fn tree_pass(&mut self, host: &mut dyn Host) -> PassReport {
        let roots = self.graph.roots();
        let all: Vec<TriggerId> = self.graph.nodes().iter().map(|node| node.id).collect();
        self.run(host, |cx| {
            for root in roots {
                visit(cx, root)?;
            }
            for id in all {
                let node = cx.graph.node(id);
                if node.state & flags::state::ACTIVE != 0
                    && node.script.as_ref().is_some_and(|vm| vm.has_threads())
                {
                    let ticked = cx.run_script(id, |vm, host| vm.tick(host).map(drop));
                    cx.confine(ticked)?;
                }
            }
            Ok(())
        })
    }

    /// Runs the registration-time activation hook, in registration order, for
    /// triggers that start active and whose script the runtime does not hold.
    pub fn start_registered_scripts(&mut self, host: &mut dyn Host) -> PassReport {
        let ids: Vec<TriggerId> = self.graph.nodes().iter().map(|node| node.id).collect();
        self.run(host, |cx| {
            for id in ids {
                let node = cx.graph.node(id);
                if node.state & flags::state::ACTIVE != 0
                    && node.property_mask & flags::property::ANIMATOR != 0
                    && node.script.is_none()
                {
                    let started = cx.activation_hook(id);
                    cx.confine(started)?;
                }
            }
            Ok(())
        })
    }

    /// Gives an active trigger the script instance another owner already ran
    /// the creation event in, then posts the main event to it.
    /// `start_registered_scripts` then leaves that trigger alone.
    pub fn adopt_script(
        &mut self,
        host: &mut dyn Host,
        id: TriggerId,
        script: Box<Vm>,
    ) -> PassReport {
        self.with_trigger(host, id, |cx| cx.adopt_script(id, script))
    }

    /// A command reached by a sequence the trigger owns
    /// (`sequence::MESSAGE_COMMAND`): its message and selector words.
    pub fn sequence_message(
        &mut self,
        host: &mut dyn Host,
        owner: TriggerId,
        message: Message,
        selector: u32,
    ) -> PassReport {
        self.with_trigger(host, owner, |cx| {
            cx.sequence_message(owner, message, selector)
        })
    }

    /// An event from the host for a trigger's script: a press of Use, or one of
    /// the character it spawned. A trigger without a running script ignores it.
    pub fn script_event(
        &mut self,
        host: &mut dyn Host,
        owner: TriggerId,
        event: u32,
        word: u32,
    ) -> PassReport {
        self.with_trigger(host, owner, |cx| {
            let node = cx.graph.node(owner);
            if node.script.is_none() || node.property_mask & flags::property::ANIMATOR == 0 {
                return Ok(());
            }
            cx.run_script(owner, |vm, host| {
                vm.character_event(event, word, host).map(drop)
            })
        })
    }

    /// The owned sequence ended or was destroyed (`80019760`).
    pub fn sequence_finished(&mut self, host: &mut dyn Host, owner: TriggerId) -> PassReport {
        self.with_trigger(host, owner, |cx| cx.sequence_finished(owner))
    }

    fn with_trigger(
        &mut self,
        host: &mut dyn Host,
        id: TriggerId,
        body: impl FnOnce(&mut Cx<'_>) -> Result<(), Halt>,
    ) -> PassReport {
        let known = self.graph.get(id).is_some();
        self.run(host, |cx| {
            if !known {
                return Err(Halt {
                    trigger: id,
                    reason: Pending::NotDerived("trigger is not in the graph"),
                });
            }
            body(cx)
        })
    }

    /// Records an item the host created for a trigger (+0x0c), for example
    /// after a range spawn request. False when the trigger is unknown or
    /// already owns one.
    pub fn attach_item(&mut self, id: TriggerId, item: ItemHandle) -> bool {
        if self
            .graph
            .get(id)
            .is_none_or(|node| node.attached.is_some())
        {
            return false;
        }
        self.graph.node_mut(id).attached = Some(item);
        true
    }

    /// Whether a trigger is marked as having got a nonzero message.
    pub fn messaged(&self, id: TriggerId) -> bool {
        let node = self.graph.get(id);
        node.is_some_and(|node| node.state & flags::state::MESSAGED != 0)
    }

    /// Its sequence used the mark up.
    pub fn clear_messaged(&mut self, id: TriggerId) {
        if self.graph.get(id).is_some() {
            self.graph.node_mut(id).state &= !flags::state::MESSAGED;
        }
    }

    /// The host destroyed an item a trigger owns. False when it was not
    /// that trigger's current item.
    pub fn item_gone(&mut self, id: TriggerId, item: ItemHandle) -> bool {
        if self
            .graph
            .get(id)
            .is_none_or(|node| node.attached != Some(item))
        {
            return false;
        }
        self.graph.node_mut(id).attached = None;
        true
    }

    /// Posts one message to one trigger (the original world post routine).
    pub fn post_message(
        &mut self,
        host: &mut dyn Host,
        from: TriggerId,
        target: TriggerId,
        message: Message,
    ) -> PassReport {
        self.run(host, |cx| {
            cx.deliver(from, super::Link::Trigger(target), message)
        })
    }

    /// Sends a trigger's own message to its links now, then clears its pending
    /// bit (the original world send routine).
    pub fn send_links(&mut self, host: &mut dyn Host, id: TriggerId) -> PassReport {
        self.run(host, |cx| send_own_message(cx, id))
    }

    /// 0x803acee0(script, 0x100) on a fresh script built from `program` for
    /// trigger `id`, which keeps it.
    pub fn post_creation_event(
        &mut self,
        host: &mut dyn Host,
        id: TriggerId,
        program: crate::mission::trigger_scripts::Program,
    ) -> PassReport {
        self.with_trigger(host, id, |cx| cx.run_creation_event(id, program))
    }

    /// Forces activation if neither active nor dead.
    pub fn force_activate(&mut self, host: &mut dyn Host, id: TriggerId) -> PassReport {
        self.run(host, |cx| {
            if cx.state(id) & 3 != 0 {
                return Ok(());
            }
            cx.apply_activation(id, Response::Activate)
        })
    }

    /// Forces deactivation if active and not dead.
    pub fn force_deactivate(&mut self, host: &mut dyn Host, id: TriggerId) -> PassReport {
        self.run(host, |cx| cx.apply_activation(id, Response::Deactivate))
    }
}

fn send_own_message(cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
    let node = cx.graph.node(id);
    let message = Message::new(node.numeric[15]);
    let links = node.links;
    let sent = if message.is_no_send() {
        Ok(())
    } else {
        links
            .into_iter()
            .try_for_each(|link| cx.deliver(id, link, message))
    };
    // A confined halt must not send the same links again on every visit.
    if sent.is_ok() || cx.halt_policy == HaltPolicy::Continue {
        let state = cx.state(id);
        cx.set_state(id, state & !flags::state::SEND_PENDING);
    }
    sent
}

fn visit(cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
    let visited = visit_own(cx, id);
    cx.confine(visited)
}

fn visit_own(cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
    let state = cx.state(id);
    if state & flags::state::DEAD != 0 {
        return Ok(());
    }
    let active = state & flags::state::ACTIVE != 0;
    let response = if active {
        cx.active_update(id)?
    } else {
        cx.inactive_update(id)?
    };
    cx.record(Event::Updated {
        trigger: id,
        active,
        response,
    });
    if cx.state(id) & flags::state::SEND_PENDING != 0 {
        send_own_message(cx, id)?;
    }
    match response {
        Response::Kill => {
            let state = cx.state(id);
            if state & 3 == flags::state::ACTIVE {
                cx.set_state(id, state & !flags::state::ACTIVE);
                cx.record(super::Event::Deactivated(id));
                cx.deactivation_hook(id)?;
            }
            let state = cx.state(id);
            cx.set_state(id, state | flags::state::DEAD);
            cx.record(Event::Killed(id));
        }
        Response::Activate | Response::Deactivate => cx.apply_activation(id, response)?,
        // The original calls a no-op for active triggers here.
        Response::Keep | Response::Other(_) => {}
    }
    if cx.state(id) & flags::state::ACTIVE != 0 {
        let children = cx.graph.node(id).children.clone();
        for child in children {
            visit(cx, child)?;
        }
    }
    Ok(())
}
