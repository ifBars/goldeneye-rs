//! The script VM's host over the dispatch context.

use super::Work;
use crate::mission::objectives::ObjectiveRegistry;
use crate::mission::trigger_handlers::{Link as ScriptLink, Message as ScriptMessage, Target};
use crate::mission::trigger_scripts::{
    CreateGate, ScriptDiagnostic, ScriptEffect, ScriptHost, ScriptQuery, Vm,
};
use crate::mission::triggers::TriggerId;
use crate::mission::triggers::runtime::{Cx, Event, Halt, HaltPolicy, Link, Message, Pending};

struct ScriptBridge<'b, 'a> {
    cx: &'b mut Cx<'a>,
    id: TriggerId,
    halt: Option<Halt>,
}

impl Cx<'_> {
    /// The eight references as handlers and scripts read them: seven links and
    /// the parent, each with its serialized ordinal.
    pub(in crate::mission::triggers::runtime) fn script_links(
        &self,
        id: TriggerId,
    ) -> [ScriptLink; 8] {
        let mut links = [ScriptLink::ABSENT; 8];
        for (slot, link) in links.iter_mut().enumerate() {
            let ordinal = match self.link_at(id, slot) {
                Link::Null => continue,
                Link::Trigger(target) => u32::from(self.graph.node(target).ordinal),
                Link::Blocked { ordinal } => ordinal,
            };
            *link = ScriptLink {
                ordinal: ordinal as i32,
                bound: true,
            };
        }
        links
    }

    fn link_at(&self, id: TriggerId, slot: usize) -> Link {
        let node = self.graph.node(id);
        match node.links.get(slot) {
            Some(&link) => link,
            None => node.parent.map_or(Link::Null, Link::Trigger),
        }
    }

    pub(super) fn target_link(&self, id: TriggerId, target: Target) -> Link {
        match target {
            Target::SelfTrigger => Link::Trigger(id),
            Target::Link(slot) => self.link_at(id, slot),
        }
    }

    /// Runs `body` on the trigger's VM, which is moved out of the graph for
    /// the duration. A trigger without a VM does nothing.
    pub(in crate::mission::triggers::runtime) fn run_script(
        &mut self,
        id: TriggerId,
        body: impl FnOnce(
            &mut Vm,
            &mut dyn ScriptHost,
        ) -> Result<(), crate::mission::trigger_scripts::Pending>,
    ) -> Result<(), Halt> {
        if self.graph.node(id).script_halted {
            return Ok(());
        }
        let Some(mut vm) = self.graph.node_mut(id).script.take() else {
            return Ok(());
        };
        let instance = self.graph.node(id).animator;
        let mut bridge = ScriptBridge {
            cx: self,
            id,
            halt: None,
        };
        let result = body(&mut vm, &mut bridge);
        let halt = bridge.halt;
        // A destroyed or replaced instance is not put back.
        let node = self.graph.node_mut(id);
        let kept = node.animator == instance && node.script.is_none();
        if kept {
            node.script = Some(vm);
        }
        // The interrupted instruction cannot be resumed in the middle.
        if kept && self.halt_policy == HaltPolicy::Continue && (halt.is_some() || result.is_err()) {
            self.graph.node_mut(id).script_halted = true;
        }
        let ran = match (halt, result) {
            (Some(halt), _) => Err(halt),
            (None, Err(pending)) => Err(Halt {
                trigger: id,
                reason: Pending::Script(pending.missing),
            }),
            (None, Ok(())) => Ok(()),
        };
        self.confine_step(ran)
    }
}

impl ScriptHost for ScriptBridge<'_, '_> {
    fn deliver(&mut self, vm: &mut Vm, target: Target, msg: ScriptMessage) -> Option<()> {
        if self.halt.is_some() {
            return None;
        }
        let link = self.cx.target_link(self.id, target);
        let instance = self.cx.graph.node(self.id).animator;
        // Lend the running instance back, so a delivery that reaches this
        // trigger again runs the same VM.
        let stand_in = vm.vacant();
        self.cx.graph.node_mut(self.id).script = Some(Box::new(std::mem::replace(vm, stand_in)));
        let result = self.cx.deliver(self.id, link, Message::new(msg.0));
        let node = self.cx.graph.node_mut(self.id);
        let returned = if node.animator == instance {
            node.script.take()
        } else {
            None
        };
        let replaced = returned.is_none();
        if let Some(owned) = returned {
            *vm = *owned;
        }
        self.halt = result.err().or(replaced.then_some(Halt {
            trigger: self.id,
            reason: Pending::ScriptReplaced,
        }));
        self.halt.is_none().then_some(())
    }

    fn resource_query(&mut self, token: u32) -> Option<u32> {
        self.cx.host.resource_query(token)
    }

    fn resource_notify(&mut self, token: u32, value: u32) {
        self.cx.issue(
            self.id,
            Work::ResourceNotify {
                token,
                value,
                with_sender: true,
            },
        );
    }

    fn objectives(&mut self) -> Option<&mut ObjectiveRegistry> {
        self.cx.host.objectives()
    }

    fn active_difficulty(&mut self) -> Option<u8> {
        self.cx.host.active_difficulty()
    }

    fn notice(&mut self, token: u32) {
        self.cx.issue(self.id, Work::Notice(token));
    }

    fn query(&mut self, query: ScriptQuery) -> Option<u32> {
        self.cx.host.script_query(self.id, query)
    }

    fn effect(&mut self, effect: ScriptEffect) -> Option<()> {
        // Performed or reported as pending; the script reads no result.
        self.cx.issue(self.id, Work::Script(effect));
        Some(())
    }

    fn create_gate(&mut self) -> Option<CreateGate> {
        self.cx.host.create_gate(self.id)
    }

    fn context_locked(&mut self) -> Option<bool> {
        self.cx.host.context_locked()
    }

    fn clear_context_lock(&mut self) {
        self.cx.issue(self.id, Work::ClearContextLock);
    }

    fn system_tick(&mut self) -> Option<()> {
        self.cx.host.script_system_tick(self.id)
    }

    fn frame_seconds_bits(&mut self) -> Option<u32> {
        self.cx.host.frame_seconds_bits()
    }

    fn diagnostic(&mut self, diagnostic: ScriptDiagnostic) {
        self.cx.record(Event::ScriptDiagnostic {
            trigger: self.id,
            diagnostic,
        });
    }
}
