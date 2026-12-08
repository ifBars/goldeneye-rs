//! Scoped mutable access a node invocation gets to its evaluation's shared
//! state. Created only after the live lease is checked against the same
//! Arena/Context instances; it cannot outlive the call. Effects are applied
//! immediately, so a later Pending or Err in the node keeps them.
use super::super::Context;
use crate::animation::composition::Scratch;
use anyhow::{Context as _, Result, ensure};

pub struct NodeContext<'a> {
    context: &'a mut Context,
    pose: &'a mut Option<Scratch>,
    ordinal: u64,
}
impl<'a> NodeContext<'a> {
    pub(super) fn new(
        context: &'a mut Context,
        pose: &'a mut Option<Scratch>,
        ordinal: u64,
    ) -> Self {
        Self {
            context,
            pose,
            ordinal,
        }
    }
    /// The evaluation scope (Context holder) ordinal.
    pub fn ordinal(&self) -> u64 {
        self.ordinal
    }
    pub fn flags(&self) -> Option<u32> {
        self.context.flags
    }
    /// Shared flag OR at its source point (single flag owner).
    pub fn or_flags(&mut self, bits: u32) -> Result<()> {
        let flags = self
            .context
            .flags
            .context("shared animation flags unknown")?;
        self.context.flags = Some(flags | bits);
        Ok(())
    }
    /// 806426b0 bone written-mask OR. The words must already be known (the
    /// evaluator clears them before the layer's first node).
    pub fn or_written_mask(&mut self, mask: [u32; 4]) -> Result<()> {
        let words = &mut self.context.masks[0];
        ensure!(
            words.iter().all(Option::is_some),
            "shared written-mask words are unknown"
        );
        for (word, bits) in words.iter_mut().zip(mask) {
            *word = word.map(|w| w | bits);
        }
        Ok(())
    }
    /// The scope's pose scratch, created on the first actual write. A later
    /// request must describe the same skeleton.
    pub fn scratch(&mut self, bones: usize, auxiliary: u32, budget: usize) -> Result<&mut Scratch> {
        if self.pose.is_none() {
            *self.pose = Some(Scratch::new(bones, auxiliary, budget)?);
        }
        let pose = self.pose.as_mut().expect("scope scratch present");
        ensure!(
            pose.locals().len() == bones,
            "scope scratch belongs to a different skeleton"
        );
        Ok(pose)
    }
    pub fn has_scratch(&self) -> bool {
        self.pose.is_some()
    }
}
