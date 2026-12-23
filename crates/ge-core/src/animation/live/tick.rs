//! One slot of the animator virtual +18: list maintenance (`80320d60`), then
//! per node the transition scalar (`80320f30`) and the node virtual +28.
use crate::animation::{
    clock::{TransitionState, advance_transition},
    layers::NodeId,
};
use anyhow::Result;

/// Node header flag bit that asks maintenance to destroy the node.
const FINISHED: u32 = 0x4_0000;
/// Slot flag bit 0 gates maintenance.
const MAINTAINED: u16 = 1;

/// The node owners behind one slot list.
pub trait Nodes {
    fn flags(&mut self, id: NodeId) -> Result<u32>;
    /// The pointees of node +30 and +38.
    fn transition(&mut self, id: NodeId) -> Result<TransitionState>;
    fn set_transition(&mut self, id: NodeId, state: TransitionState) -> Result<()>;
    /// Unlink and destroy one node.
    fn destroy(&mut self, id: NodeId) -> Result<()>;
    /// The node's virtual +28.
    fn update(&mut self, id: NodeId) -> Result<()>;
}

/// `nodes` is newest first. Maintenance keeps at most `maximum` nodes and none
/// older than the first one whose transition has completed. `delta_bits` is the
/// absolute component step.
pub fn tick_slot(
    nodes: &[NodeId],
    slot_flags: u16,
    maximum: u8,
    delta_bits: u32,
    owner: &mut impl Nodes,
) -> Result<()> {
    let mut kept = Vec::new();
    if slot_flags & MAINTAINED != 0 {
        let mut count = 0u32;
        let mut stop = false;
        for &id in nodes {
            stop |= u32::from(maximum) <= count;
            if stop || owner.flags(id)? & FINISHED != 0 {
                owner.destroy(id)?;
                continue;
            }
            stop |= f32::from_bits(owner.transition(id)?.scalar_bits) >= 1.0;
            count += 1;
            kept.push(id);
        }
    } else {
        kept.extend_from_slice(nodes);
    }
    for id in kept {
        let state = owner.transition(id)?;
        let next = advance_transition(state, delta_bits)?;
        if next != state {
            owner.set_transition(id, next)?;
        }
        owner.update(id)?;
    }
    Ok(())
}
