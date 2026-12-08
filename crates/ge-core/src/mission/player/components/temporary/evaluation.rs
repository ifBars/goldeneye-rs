//! Bridge from the outer evaluator to the actual temporary animator. Slot fields
//! are its real retained bytes; the direct list is its real node links.
use super::{Animator, SamplingSource, prepare};
use crate::animation::{
    composition,
    frame::cache::Cache,
    layers::NodeId,
    nodes::Kind,
    scratch::evaluation::{Layers, NodeContext, Read, Step, Tail},
    script_child::{
        evaluation::{Boundary as GuardBoundary, Outcome, Trace},
        sample,
    },
};
use anyhow::{Context, Result, ensure};

/// One evaluation's view of the actual temporary. Record-cache writes and the
/// final commit mutate this animator; first-bind history lives elsewhere.
pub(super) struct Bridge<'a, S> {
    pub animator: &'a mut Animator,
    pub head: Option<NodeId>,
    pub skin: &'a mut S,
    pub prepares: &'a mut Vec<prepare::Prepare>,
    pub guards: &'a mut Vec<Trace>,
    pub samples: &'a mut Vec<sample::Cursor>,
    pub cache: &'a mut Cache,
}
fn known<T>(value: Option<T>) -> Read<T> {
    value.map_or(Read::Unknown, Read::Known)
}
fn slot_field(slot: u8, at: usize) -> usize {
    0x138 + 0x20 * usize::from(slot) + at
}
impl<S: SamplingSource> Bridge<'_, S> {
    /// Owner reads captured for the sampler at this invocation.
    fn sample_inputs(&self, slot: u8, successes: u32) -> sample::NodeInputs {
        let animator = &*self.animator;
        let masks: Option<Vec<u32>> = (0..4)
            .map(|lane| animator.word(slot_field(slot, 0x10 + 4 * lane)))
            .collect();
        sample::NodeInputs {
            component_flags: known(animator.byte(0x135)),
            slot_masks: known(masks.map(|m| [m[0], m[1], m[2], m[3]])),
            skeleton: animator.skeleton().map(|s| sample::SkeletonView {
                primary: sample::SkinPair {
                    file: s.primary().file,
                    reference: s.primary().reference,
                },
                secondary: s.secondary().map(|p| sample::SkinPair {
                    file: p.file,
                    reference: p.reference,
                }),
                bones: s.skeleton().bones().len(),
                auxiliary_words: s.auxiliary().len(),
            }),
            prior_successes: successes,
        }
    }
}
impl<S: SamplingSource> Layers for Bridge<'_, S> {
    fn skeleton_present(&mut self) -> Result<bool> {
        let Some(skeleton) = self.animator.skeleton() else {
            return Ok(false);
        };
        ensure!(
            skeleton.animator() == Some(self.animator.identity()),
            "temporary skeleton belongs to another animator"
        );
        Ok(true)
    }
    fn active_count(&mut self) -> Result<Read<u8>> {
        Ok(known(self.animator.byte(0x130)))
    }
    fn weight_bits(&mut self, slot: u8) -> Result<Read<u32>> {
        Ok(known(self.animator.word(slot_field(slot, 0xc))))
    }
    fn tail(&mut self, slot: u8) -> Result<Read<Tail>> {
        let ids = self.animator.node_ids();
        if slot == 0
            && let Some(head) = self.head
        {
            // Slot0 words were superseded by the direct prepend; walk its
            // real links from HEAD to TAIL within the allocated node bound.
            let mut tail = head;
            let mut links = ids.links(head).context("temporary head links absent")?;
            ensure!(
                links.slot == 0 && links.previous.is_none(),
                "temporary head is not the slot0 list head"
            );
            for _ in 0..self.animator.script_children().len() {
                let Some(next) = links.next else {
                    return Ok(Read::Known(Tail::Node(tail)));
                };
                tail = next;
                links = ids.links(next).context("temporary list links absent")?;
                ensure!(links.slot == 0, "temporary list crosses slots");
            }
            anyhow::bail!("temporary list walk exceeds its node allocation");
        }
        Ok(match self.animator.word(slot_field(slot, 4)) {
            Some(0) => Read::Known(Tail::Null),
            _ => Read::Unknown,
        })
    }
    fn prepare(&mut self, _slot: u8) -> Result<Step<()>> {
        let skeleton = self
            .animator
            .skeleton()
            .context("temporary prepare skeleton absent")?;
        let resume = self
            .prepares
            .last()
            .is_some_and(|prepare| prepare.returned().is_none());
        if !resume {
            self.prepares.try_reserve(1)?;
            self.prepares
                .push(prepare::Prepare::new(skeleton.primary()));
        }
        let prepare = self.prepares.last_mut().expect("retained prepare");
        ensure!(
            prepare.primary() == skeleton.primary(),
            "temporary skeletal primary changed during preparation"
        );
        prepare.advance(self.skin, skeleton.auxiliary().len())
    }
    fn invoke(
        &mut self,
        node: NodeId,
        slot: u8,
        successes: u32,
        cx: &mut NodeContext<'_>,
    ) -> Result<Step<u8>> {
        let ids = self.animator.node_ids();
        ensure!(
            ids.kind(node) == Some(Kind::Script)
                && ids.links(node).is_some_and(|links| links.slot == slot),
            "temporary evaluated node is not a linked script child"
        );
        let resumed = self.samples.iter().position(|cursor| {
            cursor.scope() == cx.ordinal() && cursor.node() == node && cursor.returned().is_none()
        });
        let index = match resumed {
            Some(index) => index,
            None => {
                // Entry guards first; only their Sampling boundary samples.
                let animator = &*self.animator;
                let trace = animator
                    .script_children()
                    .evaluate_guard(node, || Ok(animator.word(0x20)))?;
                self.guards.try_reserve(1)?;
                self.guards.push(trace);
                match trace.outcome {
                    Outcome::Returned(byte) => return Ok(Step::Done(byte)),
                    Outcome::Pending(GuardBoundary::Sampling) => {}
                    Outcome::Pending(_) => return Ok(Step::Pending),
                }
                self.samples.try_reserve(1)?;
                self.samples
                    .push(sample::Cursor::new(cx.ordinal(), node, slot));
                self.samples.len() - 1
            }
        };
        let inputs = self.sample_inputs(slot, successes);
        let cursor = &mut self.samples[index];
        self.animator
            .temporary_scripts_mut()
            .sample(cursor, inputs, cx, self.cache, self.skin)
    }
    fn commit(&mut self, scratch: &composition::Scratch) -> Result<Step<()>> {
        ensure!(
            self.animator.commit_temporary_scratch(scratch)?,
            "accumulated commit did not reach the temporary skeleton"
        );
        Ok(Step::Done(()))
    }
    fn previous(&mut self, node: NodeId) -> Result<Read<Option<NodeId>>> {
        Ok(known(
            self.animator
                .node_ids()
                .links(node)
                .map(|links| links.previous),
        ))
    }
}
