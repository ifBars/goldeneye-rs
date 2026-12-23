//! The per-frame entry points of a bound animator: the virtual +18 tick over
//! its own slot lists and the `80306d70` pose evaluation and commit.
use super::*;
use crate::animation::{
    clock::{TransitionState, transition_delta},
    layers::NodeId,
    live::{NodePose, Nodes, SlotState, Unreconstructed, compose, tick_slot},
    nodes::Kind,
    script_child::{self, destroy, sample, tick},
};
use anyhow::{Context, Result};

/// Animator +0x0c bit that skips node +28 for one tick.
const SKIP_NODE_UPDATE: u16 = 8;

impl super::super::Preparation {
    /// Virtual +18 without its trailing evaluation. `open` supplies the
    /// resident bodies of one script binding.
    pub fn tick_animator<S: tick::Source>(
        &mut self,
        receiver: Identity,
        inputs: tick::Inputs,
        open: impl FnMut(script_child::Binding) -> Result<S>,
    ) -> Result<()> {
        self.mode_animator_mut(receiver)?.tick(inputs, open)
    }

    /// `80306d70`. Returns whether the pose was committed to the skeleton.
    pub fn evaluate_animator(
        &mut self,
        receiver: Identity,
        source: &mut impl sample::ClipSource,
    ) -> Result<bool> {
        self.mode_animator_mut(receiver)?.evaluate_live(source)
    }

    /// `801017e0`: write the coordinate of a slot's newest script node.
    pub fn set_head_coordinate(&mut self, receiver: Identity, slot: u8, bits: u32) -> Result<()> {
        let owner = self.mode_animator_mut(receiver)?;
        let head = owner
            .layers
            .as_ref()
            .context("coordinate layers absent")?
            .slots()
            .get(usize::from(slot))
            .context("coordinate slot exceeds four")?
            .nodes_head()
            .first()
            .copied();
        // Controls are not the anim control class and are left alone.
        if let Some(id) = head
            && owner.node_ids.kind(id) == Some(Kind::Script)
        {
            owner.script_children.store_through_parameter(id, bits)?;
        }
        Ok(())
    }
}

struct Owner<'a, S, F: FnMut(script_child::Binding) -> Result<S>> {
    animator: &'a mut Animator,
    inputs: tick::Inputs,
    open: F,
    slot: usize,
    skip_updates: bool,
}

impl<S: tick::Source, F: FnMut(script_child::Binding) -> Result<S>> Owner<'_, S, F> {
    fn kind(&self, id: NodeId) -> Result<Kind> {
        self.animator
            .node_ids
            .kind(id)
            .context("ticked node identity absent")
    }
}

impl<S: tick::Source, F: FnMut(script_child::Binding) -> Result<S>> Nodes for Owner<'_, S, F> {
    fn flags(&mut self, id: NodeId) -> Result<u32> {
        match self.kind(id)? {
            Kind::Control => Ok(self
                .animator
                .controls
                .get(id)
                .context("ticked control absent")?
                .flags()),
            Kind::Script => self
                .animator
                .script_children
                .get(id)
                .and_then(|h| h.word(0x20))
                .context("ticked script flags unknown"),
        }
    }
    fn transition(&mut self, id: NodeId) -> Result<TransitionState> {
        match self.kind(id)? {
            Kind::Control => {
                let control = self
                    .animator
                    .controls
                    .get(id)
                    .context("ticked control absent")?;
                Ok(TransitionState {
                    scalar_bits: control.transition_bits(),
                    reciprocal_bits: control.rate_bits(),
                })
            }
            Kind::Script => {
                let header = self
                    .animator
                    .script_children
                    .get(id)
                    .context("ticked script absent")?;
                Ok(TransitionState {
                    scalar_bits: header.word(0x34).context("transition scalar unknown")?,
                    reciprocal_bits: header.word(0x3c).context("transition rate unknown")?,
                })
            }
        }
    }
    fn set_transition(&mut self, id: NodeId, state: TransitionState) -> Result<()> {
        let (scalar, rate) = (state.scalar_bits, state.reciprocal_bits);
        match self.kind(id)? {
            Kind::Control => self.animator.controls.set_transition(id, scalar, rate),
            Kind::Script => self
                .animator
                .script_children
                .set_transition(id, scalar, rate),
        }
    }
    fn destroy(&mut self, id: NodeId) -> Result<()> {
        let kind = self.kind(id)?;
        self.animator
            .layers
            .as_mut()
            .context("destroyed node layers absent")?
            .remove_node(self.slot, id)?;
        self.animator.node_ids.unlink(id)?;
        match kind {
            Kind::Control => self.animator.controls.destroy(id)?,
            Kind::Script => {
                let mut destructor = self.animator.script_children.begin_destructor(id)?;
                if !matches!(
                    self.animator
                        .script_children
                        .advance_destructor(&mut destructor)?,
                    destroy::Step::Returned(_)
                ) {
                    return Err(Unreconstructed("script destructor dependency").into());
                }
            }
        }
        self.animator.node_ids.retire(id)?;
        Ok(())
    }
    fn update(&mut self, id: NodeId) -> Result<()> {
        if self.skip_updates {
            return Ok(());
        }
        match self.kind(id)? {
            Kind::Control => {
                // 80325310: only a playing control reaches 80322670.
                if self.flags(id)? & 2 != 0 {
                    return Err(Unreconstructed("playing control update").into());
                }
                Ok(())
            }
            Kind::Script => {
                let header = self
                    .animator
                    .script_children
                    .get(id)
                    .context("ticked script absent")?;
                if header.body_bound() != Some(true) {
                    return Ok(());
                }
                let binding = header.cached().context("ticked script binding absent")?;
                let mut source = (self.open)(binding)?;
                self.animator
                    .script_children
                    .tick(id, &mut source, self.inputs)
            }
        }
    }
}

impl Animator {
    fn header_flags(&self) -> Result<u16> {
        Ok(u16::from_be_bytes([
            self.byte(0xc).context("animator flags unknown")?,
            self.byte(0xd).context("animator flags unknown")?,
        ]))
    }

    fn tick<S: tick::Source>(
        &mut self,
        mut inputs: tick::Inputs,
        open: impl FnMut(script_child::Binding) -> Result<S>,
    ) -> Result<()> {
        // 80308b40 without an LOD table.
        ensure!(
            self.word(0x11c) == Some(0),
            Unreconstructed("LOD table selection")
        );
        self.bytes[0x135] = Some(0);
        let speed = self.word(0x108).context("animator speed unknown")?;
        inputs.component_speed_bits = speed;
        let delta = transition_delta(speed, inputs.step_bits)?;
        let flags = self.header_flags()?;
        let count = self.byte(0x130).context("animator slot count unknown")?;
        ensure!(count <= 4, "animator slot count exceeds four");
        let mut owner = Owner {
            animator: self,
            inputs,
            open,
            slot: 0,
            skip_updates: flags & SKIP_NODE_UPDATE != 0,
        };
        for slot in 0..usize::from(count) {
            let layers = owner
                .animator
                .layers
                .as_ref()
                .context("ticked layers absent")?;
            let state = &layers.slots()[slot];
            let nodes = state.nodes_head().to_vec();
            let slot_flags = state.flags_raw();
            let maximum = owner
                .animator
                .byte(0x138 + slot * 0x20 + 10)
                .context("slot node limit unknown")?;
            owner.slot = slot;
            tick_slot(&nodes, slot_flags, maximum, delta, &mut owner)?;
        }
        let flags = self.header_flags()?;
        self.half_store(0xc, flags & !SKIP_NODE_UPDATE);
        self.mirror_mode_layers();
        Ok(())
    }

    fn evaluate_live(&mut self, source: &mut impl sample::ClipSource) -> Result<bool> {
        let Some(runtime) = self.skeleton.as_ref() else {
            return Ok(false);
        };
        let pair = |binding: ResourceBinding| sample::SkinPair {
            file: binding.file,
            reference: binding.reference,
        };
        let view = sample::SkeletonView {
            primary: pair(runtime.primary()),
            secondary: runtime.secondary().map(pair),
            bones: runtime.skeleton().bones().len(),
            auxiliary_words: runtime.auxiliary().len(),
        };
        let component_flags = self.byte(0x135).context("component flags unknown")?;
        let reference = self.word(0x20).context("animator reference unknown")?;
        let count = self.byte(0x130).context("animator slot count unknown")?;
        ensure!(count <= 4, "animator slot count exceeds four");
        let layers = self.layers.as_ref().context("evaluated layers absent")?;
        let mut members = Vec::new();
        for (slot, state) in layers.slots().iter().take(usize::from(count)).enumerate() {
            let start = 0x138 + slot * 0x20;
            let mut mask = [0; 4];
            for (lane, word) in mask.iter_mut().enumerate() {
                *word = match state.bone_mask_words() {
                    Some(words) => words[lane],
                    None => self
                        .word(start + 0x10 + lane * 4)
                        .context("slot mask unknown")?,
                };
            }
            members.push((
                state.weight_bits(),
                state.flags_raw(),
                mask,
                state.nodes_head().to_vec(),
            ));
        }
        let slots: Vec<_> = members
            .iter()
            .map(|(weight_bits, flags, mask, nodes)| SlotState {
                weight_bits: *weight_bits,
                flags: *flags,
                mask: *mask,
                nodes,
            })
            .collect();
        let scripts = &mut self.script_children;
        let controls = &self.controls;
        let ids = &self.node_ids;
        let locals = compose(view.bones, &slots, |id, slot_mask, successes| {
            match ids.kind(id).context("evaluated node identity absent")? {
                Kind::Control => Ok(NodePose::Captured(
                    controls
                        .get(id)
                        .context("evaluated control absent")?
                        .locals()?
                        .to_vec(),
                )),
                Kind::Script => scripts.evaluate_live(
                    id,
                    sample::LiveInputs {
                        skeleton: view,
                        component_flags,
                        animator_reference: reference,
                        slot_mask,
                        successes,
                    },
                    source,
                ),
            }
        })?;
        let Some(locals) = locals else {
            return Ok(false);
        };
        self.skeleton
            .as_mut()
            .context("evaluated skeleton absent")?
            .commit_live(&locals)?;
        Ok(true)
    }
}
