//! Group-zero Tutorial hint rows from the hint spreadsheet.
//!
//! The native catalog loader copies each 0x68-byte group-zero row into a
//! key-sorted runtime table. This reader preserves source order, duplicates and
//! every raw word; ordering, duplicate rejection and display rules belong to
//! `ge-core::hud::hints`. Text and icon words stay opaque tokens: no string
//! table is read here.
use super::{HINT_RESOURCE, HINT_SHEET};
use crate::{binary::Bytes, edb::Edb, spreadsheet};
use anyhow::{Context, Result, ensure};

/// Source row width read by the native loader.
pub const HINT_ROW_BYTES: usize = 0x68;
/// Body text tokens per row; the native consumer indexes them by variant.
pub const HINT_BODY_TOKENS: usize = 20;

/// One raw hint row. Field names describe the native consumer offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HintRow {
    /// `+0x00`: unsigned lookup key.
    pub key: u32,
    /// `+0x04`: title text token used by the full panel.
    pub title_text_raw: u32,
    /// `+0x08..+0x58`: body text tokens indexed by the selected variant.
    pub body_text_raw: [u32; HINT_BODY_TOKENS],
    /// `+0x58`: picture selector passed to the panel picture element.
    pub picture_raw: u32,
    /// `+0x5c`: button/icon token, admitted only with its typed prefix.
    pub icon_raw: u32,
    /// `+0x60`: follow-up hint token.
    pub next_hint_raw: u32,
    /// `+0x64`: flag word; bit 0 selects the non-blocking compact form.
    pub flags_raw: u32,
}

impl HintRow {
    fn parse(row: &[u8]) -> Result<Self> {
        ensure!(
            row.len() == HINT_ROW_BYTES,
            "hint row width does not match the native stride"
        );
        let bytes = Bytes(row);
        let mut body_text_raw = [0; HINT_BODY_TOKENS];
        for (index, token) in body_text_raw.iter_mut().enumerate() {
            *token = bytes.u32(8 + 4 * index)?;
        }
        Ok(Self {
            key: bytes.u32(0)?,
            title_text_raw: bytes.u32(4)?,
            body_text_raw,
            picture_raw: bytes.u32(0x58)?,
            icon_raw: bytes.u32(0x5c)?,
            next_hint_raw: bytes.u32(0x60)?,
            flags_raw: bytes.u32(0x64)?,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub rows: usize,
}

#[derive(Debug)]
pub struct HintSheet {
    rows: Vec<HintRow>,
    first_row: usize,
}

impl HintSheet {
    /// Read the supported hint resource. A missing sheet or group is an error
    /// here; the native loader's diagnostic-only branch is a separate runtime
    /// outcome (`ge-core::hud::hints::HintSource::SheetMissing`).
    pub fn read(edb: &Edb, budget: Budget) -> Result<Self> {
        ensure!(
            edb.header.hash == HINT_RESOURCE && edb.header.version == 263,
            "hint sheet requires the supported Tutorial hint resource"
        );
        ensure!(
            edb.header.payload_bytes <= 1024 * 1024,
            "hint resource exceeds host byte budget"
        );
        let sheet = edb
            .spreadsheet(HINT_SHEET)?
            .context("hint spreadsheet is absent")?;
        let group = sheet
            .group(
                0,
                HINT_ROW_BYTES,
                spreadsheet::Budget {
                    group_fields: 1,
                    rows: budget.rows,
                    row_bytes: HINT_ROW_BYTES,
                },
            )?
            .context("hint spreadsheet group zero is absent")?;
        let first_row = group
            .block_address
            .checked_add(4)
            .context("hint first-row address overflow")?;
        let mut rows = Vec::new();
        rows.try_reserve_exact(group.row_count)
            .context("allocating bounded hint rows")?;
        for index in 0..group.row_count {
            rows.push(HintRow::parse(group.row(index)?)?);
        }
        Ok(Self { rows, first_row })
    }

    /// Rows in source order, including duplicate keys.
    pub fn rows(&self) -> &[HintRow] {
        &self.rows
    }

    pub fn first_row_address(&self) -> usize {
        self.first_row
    }

    pub fn into_rows(self) -> Vec<HintRow> {
        self.rows
    }
}

#[cfg(test)]
#[path = "tests/tutorial_hints.rs"]
mod tests;
