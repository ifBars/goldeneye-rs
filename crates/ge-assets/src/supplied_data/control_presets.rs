//! One row of the control preset table that `ConfigManager::Init` copies into a
//! user record. Values stay in the verified retained DATA owner.
use super::SuppliedData;
use anyhow::{Result, ensure};

pub const CONTROL_PRESETS: u32 = 5;
pub const CONTROL_PRESET_WORDS: usize = 18;
/// Source base of the table in the supported image's DATA section.
const TABLE_ADDRESS: u32 = 0x8057_dcb0;
const STRIDE: u32 = CONTROL_PRESET_WORDS as u32 * 4;

impl SuppliedData {
    /// The raw words of preset row `preset`.
    pub fn control_preset(&self, preset: u32) -> Result<[u32; CONTROL_PRESET_WORDS]> {
        self.control_preset_at(TABLE_ADDRESS, preset)
    }
    pub(crate) fn control_preset_at(
        &self,
        table: u32,
        preset: u32,
    ) -> Result<[u32; CONTROL_PRESET_WORDS]> {
        ensure!(
            preset < CONTROL_PRESETS,
            "control preset is outside its table"
        );
        let row = super::field(table, preset * STRIDE)?;
        let mut words = [0; CONTROL_PRESET_WORDS];
        for (index, word) in words.iter_mut().enumerate() {
            *word = self.data.u32(super::field(row, index as u32 * 4)?)?;
        }
        Ok(words)
    }
}

#[cfg(test)]
#[path = "tests/control_presets.rs"]
mod tests;
