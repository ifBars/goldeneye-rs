//! 80101c90 on one retained animator: 80320e40(slot, 0) for each of the four
//! physical slots, whatever the active count. Every node is unlinked from the
//! head, then its virtual destructor runs. Slot weights, flags and the active
//! count are not written.
use super::*;
use crate::animation::{
    layers::NodeId,
    nodes::Kind,
    script_child::destroy::{ChildDependency, Destructor, Step as ChildStep},
};
use crate::mission::player::constructor::initializer_tail::Step;
use anyhow::Context;

/// Resumable position of one component's flush.
#[derive(Debug, Default)]
pub struct SlotFlush {
    receiver: Option<Identity>,
    slot: usize,
    /// An unlinked script whose destructor has not returned.
    child: Option<Destructor>,
    scripts: usize,
    controls: usize,
    returned: bool,
}
impl SlotFlush {
    pub fn scripts(&self) -> usize {
        self.scripts
    }
    pub fn controls(&self) -> usize {
        self.controls
    }
    pub fn returned(&self) -> bool {
        self.returned
    }
}

fn dependency(dependency: ChildDependency) -> &'static str {
    match dependency {
        ChildDependency::ChildState => "player_reset_script_destructor_state",
        ChildDependency::ChildReferenceList => "player_reset_script_reference_list",
        ChildDependency::LinkedBaseChild => "player_reset_script_linked_child",
    }
}

impl super::super::Preparation {
    pub fn flush_mode_slots(
        &mut self,
        receiver: Identity,
        flush: &mut SlotFlush,
    ) -> Result<Step<()>> {
        ensure!(
            flush.receiver.is_none_or(|owner| owner == receiver),
            "slot flush cursor belongs to another animator"
        );
        let animator = self.mode_animator_mut(receiver)?;
        flush.receiver = Some(receiver);
        animator.flush_slots(flush)
    }
}

impl Animator {
    fn flush_slots(&mut self, flush: &mut SlotFlush) -> Result<Step<()>> {
        if flush.returned {
            return Ok(Step::Done(()));
        }
        loop {
            if let Some(mut destructor) = flush.child {
                let step = self.script_children.advance_destructor(&mut destructor)?;
                // The reached destructor phase survives a pause.
                flush.child = Some(destructor);
                match step {
                    ChildStep::Blocked(reason) => return Ok(Step::Pending(dependency(reason))),
                    ChildStep::Returned(receipt) => {
                        self.node_ids.retire(receipt.node)?;
                        flush.child = None;
                        flush.scripts += 1;
                    }
                }
                continue;
            }
            if flush.slot == 4 {
                break;
            }
            let Some(node) = self.slot_head(flush.slot) else {
                flush.slot += 1;
                continue;
            };
            self.unlink_slot_head(flush, node)?;
        }
        // Every list is empty: head and tail are known NULL again.
        for start in [0x138, 0x158, 0x178, 0x198] {
            self.word_store(start, 0);
            self.word_store(start + 4, 0);
        }
        flush.returned = true;
        Ok(Step::Done(()))
    }
    fn slot_head(&self, slot: usize) -> Option<NodeId> {
        self.layers
            .as_ref()
            .and_then(|layers| layers.slots()[slot].nodes_head().first().copied())
    }
    fn unlink_slot_head(&mut self, flush: &mut SlotFlush, node: NodeId) -> Result<()> {
        let kind = self
            .node_ids
            .kind(node)
            .context("slot node identity is not allocated")?;
        let destructor = match kind {
            // Membership is checked before any effect.
            Kind::Script => Some(self.script_children.begin_destructor(node)?),
            Kind::Control => None,
        };
        ensure!(
            self.node_ids
                .links(node)
                .is_some_and(|links| usize::from(links.slot) == flush.slot),
            "slot node belongs to another list"
        );
        self.node_ids.unlink(node)?;
        self.layers
            .as_mut()
            .and_then(|layers| layers.remove_head(flush.slot))
            .context("slot head disappeared")?;
        match destructor {
            Some(destructor) => flush.child = Some(destructor),
            None => {
                self.controls.destroy(node)?;
                self.node_ids.retire(node)?;
                flush.controls += 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "slot_flush/tests.rs"]
mod tests;
