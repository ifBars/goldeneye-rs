//! The world trigger tree pass and the external message entry points.

use super::{Cx, Graph, Halt, Host, Kinds, Message, Response, flags};
use crate::mission::triggers::TriggerId;

/// Bound on events retained per operation; later events are counted only.
pub const EVENT_LIMIT: usize = 4096;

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
}

/// Result of one operation. A halted operation keeps every state change made
/// before the halt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PassReport {
    pub events: Vec<Event>,
    pub events_dropped: usize,
    pub halted: Option<Halt>,
}

impl PassReport {
    pub fn complete(&self) -> bool {
        self.halted.is_none()
    }
}

/// Owns the trigger graph and its registered kind handlers.
pub struct Runtime {
    graph: Graph,
    kinds: Kinds,
}

impl Runtime {
    pub fn new(graph: Graph, kinds: Kinds) -> Self {
        Self { graph, kinds }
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
        let halted = {
            let mut cx = Cx {
                graph: &mut self.graph,
                host,
                kinds: &self.kinds,
                events: &mut events,
                event_limit: EVENT_LIMIT,
                events_dropped: &mut dropped,
            };
            body(&mut cx).err()
        };
        PassReport {
            events,
            events_dropped: dropped,
            halted,
        }
    }

    /// The trigger part of the world tree pass: visit every unparented trigger
    /// in registration order. The pass's world countdown timer and trailing
    /// service call are not trigger rules and are not performed here.
    pub fn tree_pass(&mut self, host: &mut dyn Host) -> PassReport {
        let roots = self.graph.roots();
        self.run(host, |cx| {
            for root in roots {
                visit(cx, root)?;
            }
            Ok(())
        })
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
    if !message.is_no_send() {
        for link in links {
            cx.deliver(id, link, message)?;
        }
    }
    let state = cx.state(id);
    cx.set_state(id, state & !flags::state::SEND_PENDING);
    Ok(())
}

fn visit(cx: &mut Cx<'_>, id: TriggerId) -> Result<(), Halt> {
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
