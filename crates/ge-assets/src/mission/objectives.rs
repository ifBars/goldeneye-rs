//! Group-zero mission objective rows from the objectives spreadsheet.
//!
//! The native loader copies each 24-byte group-zero row into a keyed runtime
//! map. This reader preserves source order, duplicates and every raw field;
//! sorting, duplicate rejection and state changes belong to
//! `ge-core::mission::objectives`. Text and hint words remain opaque tokens:
//! no string table is read here.
use super::{OBJECTIVE_RESOURCE, OBJECTIVE_SHEET};
use crate::{binary::Bytes, edb::Edb, spreadsheet};
use anyhow::{Context, Result, ensure};

/// Source row width read by the native loader.
pub const OBJECTIVE_ROW_BYTES: usize = 24;

/// One raw objective row. Field names describe the native consumer offsets;
/// they do not interpret token domains beyond what the consumers check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveRow {
    /// `+0x00`: unsigned lookup key used by the native binary search.
    pub key: u32,
    /// `+0x04`: owning level resource token (not filtered by the loader).
    pub level_resource_raw: u32,
    /// `+0x08`: announcement text token read when `flag_raw` is nonzero.
    pub title_text_raw: u32,
    /// `+0x0c`: second text token; its consumer is not yet established.
    pub detail_text_raw: u32,
    /// `+0x10`: linked tutorial-hint token or a raw sentinel.
    pub hint_raw: u32,
    /// `+0x14`: byte selecting the row title over the generic announcement.
    pub flag_raw: u8,
    /// `+0x15`: unsigned byte compared against the active difficulty byte.
    pub difficulty_raw: u8,
    /// `+0x16`: serialized state word; the native load path overwrites it.
    pub state_raw: u16,
}

impl ObjectiveRow {
    fn parse(row: &[u8]) -> Result<Self> {
        ensure!(
            row.len() == OBJECTIVE_ROW_BYTES,
            "objective row width does not match the native stride"
        );
        let bytes = Bytes(row);
        Ok(Self {
            key: bytes.u32(0)?,
            level_resource_raw: bytes.u32(4)?,
            title_text_raw: bytes.u32(8)?,
            detail_text_raw: bytes.u32(0xc)?,
            hint_raw: bytes.u32(0x10)?,
            flag_raw: row[0x14],
            difficulty_raw: row[0x15],
            state_raw: bytes.u16(0x16)?,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub rows: usize,
}

#[derive(Debug)]
pub struct ObjectiveSheet {
    rows: Vec<ObjectiveRow>,
    first_row: usize,
}

impl ObjectiveSheet {
    /// Read the supported objectives resource. A missing sheet or absent group
    /// is an error here; the native loader's diagnostic-only branch is a
    /// separate runtime outcome, not an empty successful sheet.
    pub fn read(edb: &Edb, budget: Budget) -> Result<Self> {
        ensure!(
            edb.header.hash == OBJECTIVE_RESOURCE && edb.header.version == 263,
            "objective sheet requires the supported objectives resource"
        );
        ensure!(
            edb.header.payload_bytes <= 1024 * 1024,
            "objective resource exceeds host byte budget"
        );
        let sheet = edb
            .spreadsheet(OBJECTIVE_SHEET)?
            .context("objective spreadsheet is absent")?;
        let group = sheet
            .group(
                0,
                OBJECTIVE_ROW_BYTES,
                spreadsheet::Budget {
                    group_fields: 1,
                    rows: budget.rows,
                    row_bytes: OBJECTIVE_ROW_BYTES,
                },
            )?
            .context("objective spreadsheet group zero is absent")?;
        let first_row = group
            .block_address
            .checked_add(4)
            .context("objective first-row address overflow")?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(group.row_count)
            .context("allocating bounded objective rows")?;
        for index in 0..group.row_count {
            rows.push(ObjectiveRow::parse(group.row(index)?)?);
        }
        Ok(Self { rows, first_row })
    }

    /// Rows in source order, including duplicate keys.
    pub fn rows(&self) -> &[ObjectiveRow] {
        &self.rows
    }

    pub fn first_row_address(&self) -> usize {
        self.first_row
    }

    pub fn into_rows(self) -> Vec<ObjectiveRow> {
        self.rows
    }
}

#[cfg(test)]
#[path = "tests/objectives.rs"]
mod tests;
