use super::*;
impl Store {
    pub(crate) fn set_dispatch_coordinate(&mut self, id: NodeId, bits: u32) -> Result<()> {
        let h = self
            .headers
            .get_mut(&id)
            .context("dispatch script absent")?;
        ensure!(
            h.initializer_returned(),
            "dispatch coordinate precedes factory return"
        );
        // Source re-stores +60 = header+64 with this +64 store.
        h.parameter = pointee::ParameterPointer::ConstructorInlinePhase;
        h.w(0x64, bits);
        Ok(())
    }
    pub(crate) fn copy_parent_phase(&mut self, id: NodeId, bits: u32) -> Result<()> {
        let h = self
            .headers
            .get_mut(&id)
            .context("copied script child absent")?;
        ensure!(
            h.initializer_returned(),
            "phase copy precedes actual factory return"
        );
        h.store_phase(bits);
        h.w(0x84, bits);
        Ok(())
    }
    pub(crate) fn initialize_parent_scalars(&mut self, id: NodeId, divisor: u32) -> Result<()> {
        let h = self
            .headers
            .get_mut(&id)
            .context("parent script child absent")?;
        ensure!(
            h.initializer_returned(),
            "scalar writes precede script initializer return"
        );
        h.w(0x34, 0);
        h.w(
            0x3c,
            if divisor == 0 {
                1f32
            } else {
                1f32 / (divisor as f32)
            }
            .to_bits(),
        );
        Ok(())
    }
    /// The transition clock's writes through +30 and +38, which point at this
    /// header's +34 and +3c.
    pub(crate) fn set_transition(
        &mut self,
        id: NodeId,
        scalar: u32,
        reciprocal: u32,
    ) -> Result<()> {
        let h = self
            .headers
            .get_mut(&id)
            .context("transition script absent")?;
        h.w(0x34, scalar);
        h.w(0x3c, reciprocal);
        Ok(())
    }
    pub(crate) fn store_parent_word(&mut self, id: NodeId, word: u32) -> Result<()> {
        let h = self
            .headers
            .get_mut(&id)
            .context("parent script word owner absent")?;
        ensure!(
            h.initializer_returned(),
            "parent word precedes actual factory return"
        );
        h.w(0x24, word);
        Ok(())
    }
}
impl Header {
    pub fn initializer_returned(&self) -> bool {
        matches!(
            self.stage,
            Stage::ReturnedWithoutBody | Stage::ReturnedWithoutPlay | Stage::ReturnedInitialized
        )
    }
}
