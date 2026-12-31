//! Objects that trigger records name in their own file.
use super::{Budget, payload, triggers};
use crate::edb::Table;
use anyhow::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerObject {
    pub trigger_ordinal: usize,
    /// Entity reference, resolved in the record's own file.
    pub reference: u32,
    pub header_flags_raw: u32,
    pub position_bits: [u32; 3],
    pub rotation_bits: [u32; 3],
}

/// Every record of one native type whose property 24 holds a reference.
pub(crate) fn read(
    data: &[u8],
    maps: &Table,
    map_reference: u32,
    native_type_index: u32,
    budget: Budget,
) -> Result<Option<Vec<TriggerObject>>> {
    let Some(mut records) = triggers::records(data, maps, map_reference, budget)? else {
        return Ok(None);
    };
    let mut objects = Vec::new();
    while let Some(record) = records.next_record()? {
        if record.locator.native_type_index != native_type_index {
            continue;
        }
        let common = payload::read(&record, 28)?;
        // The masks of absent properties leave the word zero.
        if common.word_78_raw == 0 {
            continue;
        }
        let xyz = |bits: [u32; 4]| [bits[0], bits[1], bits[2]];
        objects.push(TriggerObject {
            trigger_ordinal: record.locator.trigger_ordinal,
            reference: common.word_78_raw,
            header_flags_raw: common.header_flags_raw,
            position_bits: xyz(common.position_bits),
            rotation_bits: xyz(common.rotation_bits),
        });
    }
    Ok(Some(objects))
}
