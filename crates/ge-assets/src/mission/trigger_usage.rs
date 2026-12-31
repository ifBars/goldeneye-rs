//! What a map's trigger rows use, for coverage reports.
//!
//! This walks every row, including kinds the runtime cannot classify, and
//! reads the script each row names. It registers and activates nothing.
use super::{
    trigger_scripts::{self, Program},
    triggers::{self, Record},
};
use crate::edb::Table;
use anyhow::{Context, Result};

const PROPERTY_MASK: usize = 0x08;
const PROPERTIES: usize = 0x30;
const SCRIPT_BIT: u32 = 26;

/// The script a row names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Script {
    /// The row has no script field, a negative index or an empty entry.
    Absent,
    Program(Program),
    /// The index is out of budget, the program fails its bounds check, or its
    /// version is not the one the native constructor accepts.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowUsage {
    pub native_type_index: u32,
    pub script: Script,
}

/// Every trigger row of map `reference`, in source order. `None` when the map
/// is not in the table.
pub fn read(
    data: &[u8],
    maps: &Table,
    reference: u32,
    budget: trigger_scripts::Budget,
) -> Result<Option<Vec<RowUsage>>> {
    let Some(mut records) = triggers::records(
        data,
        maps,
        reference,
        triggers::Budget {
            maps: budget.maps,
            rows: budget.rows,
            types: budget.types,
        },
    )?
    else {
        return Ok(None);
    };
    let mut directory = None;
    let mut rows = Vec::new();
    while let Some(record) = records.next_record()? {
        let script = match script_index(&record)? {
            None => Script::Absent,
            Some(index) => {
                // A map without scripts has no directory, so it is located
                // only when a row names one.
                if directory.is_none() {
                    directory = trigger_scripts::directory(data, maps, reference, budget)?;
                }
                let directory = directory.as_ref().context("map script directory absent")?;
                match directory.program(index) {
                    Ok(None) => Script::Absent,
                    Ok(Some(program)) if program.version == trigger_scripts::PROGRAM_VERSION => {
                        Script::Program(program)
                    }
                    Ok(Some(_)) | Err(_) => Script::Unreadable,
                }
            }
        };
        rows.push(RowUsage {
            native_type_index: record.locator.native_type_index,
            script,
        });
    }
    Ok(Some(rows))
}

/// Properties are packed in mask order, so the script field follows one word
/// for each lower bit that is set.
fn script_index(record: &Record<'_>) -> Result<Option<usize>> {
    let mask = record.word(PROPERTY_MASK)?;
    if mask & (1 << SCRIPT_BIT) == 0 {
        return Ok(None);
    }
    let before = (mask & ((1 << SCRIPT_BIT) - 1)).count_ones() as usize;
    let index = record.word(PROPERTIES + before * 4)? as i32;
    Ok(usize::try_from(index).ok())
}

#[cfg(test)]
#[path = "tests/trigger_usage.rs"]
mod tests;
