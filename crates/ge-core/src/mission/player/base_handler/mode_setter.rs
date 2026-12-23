use super::*;

/// Interface dirty bit of a tracked primary mode change (80101640).
const PRIMARY_MODE_DIRTY: u32 = 0x2000;
use anyhow::Context;
impl Owner {
    pub(crate) fn begin_secondary_mode_update(&mut self) -> Result<()> {
        self.require(Stage::VirtualBasicComplete)?;
        self.w(0x1c0, 0);
        Ok(())
    }

    /// Returns the dirty mask 803f3150 ORs through a linked completion
    /// interface; `None` is the source NULL branch.
    pub(crate) fn begin_primary_mode_update(&mut self) -> Result<Option<u32>> {
        self.require(Stage::VirtualBasicComplete)?;
        self.w(0x1c0, 0);
        if self.completion().is_some() {
            self.w(0x6e4, 0);
            return Ok(Some(PRIMARY_MODE_DIRTY));
        }
        let interface = self
            .word(0x4f8)
            .context("primary mode dirty interface is unknown")?;
        self.w(0x6e4, 0);
        ensure!(
            interface == 0,
            "primary mode setter requires the actual interface dirty-channel provider"
        );
        Ok(None)
    }
}

#[cfg(test)]
#[path = "tests/mode_setter.rs"]
mod tests;
