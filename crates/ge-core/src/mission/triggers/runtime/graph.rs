//! Owned runtime trigger graph: root order, child lists and reference links.

use std::collections::HashMap;

use anyhow::{Context, Result, bail, ensure};

use super::{ItemHandle, KindSeed, NodeSeed};
use crate::mission::trigger_scripts::Vm;
use crate::mission::triggers::{AnimatorId, MapContext, TriggerId, TriggerKind};

/// A resolved reference slot (slots 0..=6; slot 7 is the parent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Null,
    Trigger(TriggerId),
    /// The target row exists in source but its constructor is unsupported.
    Blocked {
        ordinal: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub(super) id: TriggerId,
    pub(super) kind: TriggerKind,
    pub(super) map: MapContext,
    pub(super) zone: u16,
    pub(super) ordinal: u16,
    pub(super) room: u16,
    pub(super) header: u32,
    pub(super) property_mask: u32,
    pub(super) state: u32,
    pub(super) position_bits: [u32; 4],
    pub(super) radius_squared_bits: Option<u32>,
    pub(super) numeric: [u32; 16],
    pub(super) word74: u32,
    pub(super) word78: u32,
    pub(super) animator_index_raw: i32,
    pub(super) animator: Option<AnimatorId>,
    pub(super) attached: Option<ItemHandle>,
    /// The original's +0x8e byte (Generic sound mode).
    pub(super) mode_byte: u8,
    /// The original's +0x8f byte (variant; messages 3..=0xc write it).
    pub(super) variant_byte: u8,
    pub(super) links: [Link; 7],
    pub(super) parent: Option<TriggerId>,
    pub(super) children: Vec<TriggerId>,
    pub(super) kind_seed: KindSeed,
    pub(super) shape_attached: bool,
    /// The owned script VM (+0x84), when the runtime runs it.
    pub(super) script: Option<Box<Vm>>,
    /// The current VM halted under `HaltPolicy::Continue` and is not run again.
    pub(super) script_halted: bool,
}

impl Node {
    pub fn id(&self) -> TriggerId {
        self.id
    }
    pub fn kind(&self) -> TriggerKind {
        self.kind
    }
    pub fn map(&self) -> MapContext {
        self.map
    }
    /// Row number in the source map.
    pub fn ordinal(&self) -> u16 {
        self.ordinal
    }
    pub fn header(&self) -> u32 {
        self.header
    }
    pub fn state(&self) -> u32 {
        self.state
    }
    pub fn property_mask(&self) -> u32 {
        self.property_mask
    }
    /// The item or script definition the trigger names.
    pub fn word78(&self) -> u32 {
        self.word78
    }
    pub fn numeric(&self) -> &[u32; 16] {
        &self.numeric
    }
    pub fn links(&self) -> &[Link; 7] {
        &self.links
    }
    pub fn parent(&self) -> Option<TriggerId> {
        self.parent
    }
    pub fn children(&self) -> &[TriggerId] {
        &self.children
    }
    pub fn animator(&self) -> Option<AnimatorId> {
        self.animator
    }
    pub fn script(&self) -> Option<&Vm> {
        self.script.as_deref()
    }
    /// The owned script stopped at a missing input and will not resume.
    pub fn script_halted(&self) -> bool {
        self.script_halted
    }
    pub fn attached(&self) -> Option<ItemHandle> {
        self.attached
    }
    pub fn mode_byte(&self) -> u8 {
        self.mode_byte
    }
    pub fn variant_byte(&self) -> u8 {
        self.variant_byte
    }
    pub fn kind_seed(&self) -> KindSeed {
        self.kind_seed
    }
    pub fn position(&self) -> [f32; 3] {
        [
            f32::from_bits(self.position_bits[0]),
            f32::from_bits(self.position_bits[1]),
            f32::from_bits(self.position_bits[2]),
        ]
    }
    pub fn is_active(&self) -> bool {
        self.state & super::state::ACTIVE != 0
    }
    pub fn is_dead(&self) -> bool {
        self.state & super::state::DEAD != 0
    }
}

/// Nodes in registration (root-list) order. Parented nodes stay in the list
/// but are visited only through their parent.
#[derive(Debug, Clone)]
pub struct Graph {
    nodes: Vec<Node>,
    index: HashMap<TriggerId, usize>,
}

impl Graph {
    /// Seeds must be in registration order. Children are appended to their
    /// parent in seed order, matching the original tail insertion.
    pub fn new(seeds: Vec<NodeSeed>) -> Result<Self> {
        let mut index = HashMap::with_capacity(seeds.len());
        for (position, seed) in seeds.iter().enumerate() {
            ensure!(
                index.insert(seed.id, position).is_none(),
                "duplicate runtime trigger identity"
            );
        }
        for seed in &seeds {
            for link in seed.links {
                if let Link::Trigger(target) = link {
                    ensure!(
                        index.contains_key(&target),
                        "trigger link target is not seeded"
                    );
                }
            }
            if let Some(parent) = seed.parent {
                ensure!(index.contains_key(&parent), "trigger parent is not seeded");
            }
        }
        let mut nodes: Vec<Node> = seeds.into_iter().map(NodeSeed::into_node).collect();
        for position in 0..nodes.len() {
            if let Some(parent) = nodes[position].parent {
                let child = nodes[position].id;
                nodes[index[&parent]].children.push(child);
            }
        }
        let graph = Self { nodes, index };
        graph.check_acyclic()?;
        Ok(graph)
    }

    fn check_acyclic(&self) -> Result<()> {
        for node in &self.nodes {
            let mut cursor = node.parent;
            let mut steps = 0usize;
            while let Some(parent) = cursor {
                steps += 1;
                if steps > self.nodes.len() {
                    bail!("trigger parent chain forms a cycle");
                }
                cursor = self.nodes[self.index[&parent]].parent;
            }
        }
        Ok(())
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn get(&self, id: TriggerId) -> Option<&Node> {
        self.index.get(&id).map(|&position| &self.nodes[position])
    }

    pub fn require(&self, id: TriggerId) -> Result<&Node> {
        self.get(id)
            .context("trigger is not part of the runtime graph")
    }

    pub(super) fn node(&self, id: TriggerId) -> &Node {
        &self.nodes[self.index[&id]]
    }

    pub(super) fn node_mut(&mut self, id: TriggerId) -> &mut Node {
        let position = self.index[&id];
        &mut self.nodes[position]
    }

    pub(super) fn roots(&self) -> Vec<TriggerId> {
        self.nodes
            .iter()
            .filter(|node| node.parent.is_none())
            .map(|node| node.id)
            .collect()
    }
}
