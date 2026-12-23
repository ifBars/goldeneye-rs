use super::*;
use crate::animation::{clock::TransitionState, layers::NodeId, skeleton::LocalPose};
use anyhow::Result;
use std::collections::BTreeMap;

fn id(value: u64) -> NodeId {
    NodeId::new(value).unwrap()
}
fn pose(x: f32) -> LocalPose {
    LocalPose {
        translation_bits: [x, 0.0, 0.0, 1.0].map(f32::to_bits),
        quaternion_bits: [0.0, 0.0, 0.0, 1.0].map(f32::to_bits),
    }
}
fn x(pose: &LocalPose) -> f32 {
    f32::from_bits(pose.translation_bits[0])
}
fn slot(nodes: &[NodeId], weight: f32, flags: u16, mask: [u32; 4]) -> SlotState<'_> {
    SlotState {
        weight_bits: weight.to_bits(),
        flags,
        mask,
        nodes,
    }
}
fn script(x: f32, mask: [u32; 4], fade: f32) -> NodePose {
    NodePose::Script {
        locals: vec![pose(x); 2],
        mask,
        fade,
    }
}

#[test]
fn evaluates_oldest_first_and_fades_newer_nodes_over_it() {
    // Newest first: node 2 is newer than node 1.
    let nodes = [id(2), id(1)];
    let mut visited = Vec::new();
    let out = compose(2, &[slot(&nodes, 1.0, 3, [3, 0, 0, 0])], |node, mask, n| {
        visited.push((node, n));
        Ok(if node == id(1) {
            script(10.0, mask, 1.0)
        } else {
            script(30.0, mask, 0.25)
        })
    })
    .unwrap()
    .unwrap();
    assert_eq!(visited, [(id(1), 0), (id(2), 1)]);
    assert_eq!(x(&out[0]), 15.0);
}

#[test]
fn later_layer_blends_only_its_written_bones_by_slot_weight() {
    let base = [id(1)];
    let over = [id(2)];
    let slots = [
        slot(&base, 1.0, 3, [3, 0, 0, 0]),
        slot(&over, 0.5, 3, [1, 0, 0, 0]),
    ];
    let out = compose(2, &slots, |node, mask, _| {
        Ok(script(if node == id(1) { 2.0 } else { 6.0 }, mask, 1.0))
    })
    .unwrap()
    .unwrap();
    assert_eq!([x(&out[0]), x(&out[1])], [4.0, 2.0]);
}

#[test]
fn low_weight_and_empty_slots_are_skipped_and_snapshots_do_not_commit() {
    let nodes = [id(1)];
    let none: [NodeId; 0] = [];
    let slots = [
        slot(&none, 1.0, 3, [3, 0, 0, 0]),
        slot(&nodes, 0.0, 3, [3, 0, 0, 0]),
    ];
    assert!(
        compose(2, &slots, |_, _, _| panic!("no node is reached"))
            .unwrap()
            .is_none()
    );
    let slots = [slot(&nodes, 1.0, 3, [3, 0, 0, 0])];
    let captured = compose(2, &slots, |_, _, _| {
        Ok(NodePose::Captured(vec![pose(1.0); 2]))
    })
    .unwrap();
    assert!(captured.is_none());
}

#[test]
fn unmasked_layer_blend_over_unwritten_bones_stays_unreconstructed() {
    let base = [id(1)];
    let over = [id(2)];
    let slots = [
        slot(&base, 1.0, 3, [3, 0, 0, 0]),
        slot(&over, 0.5, 1, [1, 0, 0, 0]),
    ];
    // Every bone of a layer receives a value from a script, so only a capture
    // free layer with no written bones leaves the blend untouched.
    let out = compose(2, &slots, |node, mask, _| {
        Ok(if node == id(1) {
            script(2.0, mask, 1.0)
        } else {
            script(6.0, [0; 4], 1.0)
        })
    })
    .unwrap()
    .unwrap();
    assert_eq!([x(&out[0]), x(&out[1])], [2.0, 2.0]);
}

#[derive(Default)]
struct Owner {
    nodes: BTreeMap<NodeId, (u32, TransitionState)>,
    destroyed: Vec<NodeId>,
    updated: Vec<NodeId>,
}
impl Owner {
    fn with(entries: &[(u64, u32, f32, f32)]) -> Self {
        let mut owner = Self::default();
        for &(node, flags, scalar, reciprocal) in entries {
            owner.nodes.insert(
                id(node),
                (
                    flags,
                    TransitionState {
                        scalar_bits: scalar.to_bits(),
                        reciprocal_bits: reciprocal.to_bits(),
                    },
                ),
            );
        }
        owner
    }
    fn scalar(&self, node: u64) -> f32 {
        f32::from_bits(self.nodes[&id(node)].1.scalar_bits)
    }
}
impl Nodes for Owner {
    fn flags(&mut self, id: NodeId) -> Result<u32> {
        Ok(self.nodes[&id].0)
    }
    fn transition(&mut self, id: NodeId) -> Result<TransitionState> {
        Ok(self.nodes[&id].1)
    }
    fn set_transition(&mut self, id: NodeId, state: TransitionState) -> Result<()> {
        self.nodes.get_mut(&id).unwrap().1 = state;
        Ok(())
    }
    fn destroy(&mut self, id: NodeId) -> Result<()> {
        self.destroyed.push(id);
        Ok(())
    }
    fn update(&mut self, id: NodeId) -> Result<()> {
        self.updated.push(id);
        Ok(())
    }
}

#[test]
fn completed_transition_removes_older_nodes_and_advances_the_rest() {
    let nodes = [id(3), id(2), id(1)];
    let mut owner = Owner::with(&[(3, 0, 0.0, 0.25), (2, 0, 1.0, 0.0), (1, 0, 1.0, 0.0)]);
    tick_slot(&nodes, 3, 3, 1.0f32.to_bits(), &mut owner).unwrap();
    assert_eq!(owner.destroyed, [id(1)]);
    assert_eq!(owner.updated, [id(3), id(2)]);
    assert_eq!(owner.scalar(3), 0.25);
}

#[test]
fn finished_and_excess_nodes_are_destroyed_and_unmaintained_slots_keep_them() {
    let nodes = [id(3), id(2), id(1)];
    let mut owner = Owner::with(&[(3, 0, 0.0, 0.5), (2, 0x4_0000, 0.0, 0.5), (1, 0, 0.0, 0.5)]);
    tick_slot(&nodes, 1, 1, 1.0f32.to_bits(), &mut owner).unwrap();
    assert_eq!(owner.destroyed, [id(2), id(1)]);
    let mut owner = Owner::with(&[(3, 0x4_0000, 1.0, 0.0)]);
    tick_slot(&[id(3)], 2, 3, 1.0f32.to_bits(), &mut owner).unwrap();
    assert!(owner.destroyed.is_empty() && owner.updated == [id(3)]);
}
