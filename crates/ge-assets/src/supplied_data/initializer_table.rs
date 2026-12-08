//! Lazy access to the player initializer's supplied resource table: fourteen
//! key words, then five start words and five count words. Values stay in the
//! verified retained DATA owner; none is embedded and none is read early.
use super::{Data, SuppliedData};
use anyhow::{Result, ensure};
use std::{fmt, sync::Arc};

pub const INITIALIZER_KEYS: usize = 14;
pub const INITIALIZER_SELECTIONS: usize = 5;

/// Source base of the table record in the supported image's DATA section.
const INITIALIZER_TABLE_ADDRESS: u32 = 0x8057_4548;
const KEYS: u32 = 0x98;
const STARTS: u32 = 0xd0;
const COUNTS: u32 = 0xe4;

#[derive(Clone)]
pub struct InitializerTable {
    data: Arc<Data>,
    address: u32,
}

impl fmt::Debug for InitializerTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InitializerTable")
            .field("keys", &INITIALIZER_KEYS)
            .field("selections", &INITIALIZER_SELECTIONS)
            .finish_non_exhaustive()
    }
}

impl InitializerTable {
    fn word(&self, field: u32, index: usize, limit: usize) -> Result<u32> {
        ensure!(
            index < limit,
            "initializer table index is outside its supplied array"
        );
        let address = self
            .address
            .checked_add(field)
            .and_then(|a| a.checked_add(index as u32 * 4))
            .ok_or_else(|| anyhow::anyhow!("initializer table address overflow"))?;
        self.data.u32(address)
    }
    /// One raw key word, read when called.
    pub fn key(&self, index: usize) -> Result<u32> {
        self.word(KEYS, index, INITIALIZER_KEYS)
    }
    pub fn start(&self, selection: usize) -> Result<u32> {
        self.word(STARTS, selection, INITIALIZER_SELECTIONS)
    }
    pub fn count(&self, selection: usize) -> Result<u32> {
        self.word(COUNTS, selection, INITIALIZER_SELECTIONS)
    }
}

impl SuppliedData {
    /// Reads nothing yet.
    pub fn initializer_table(&self) -> InitializerTable {
        self.initializer_table_at(INITIALIZER_TABLE_ADDRESS)
    }
    pub(crate) fn initializer_table_at(&self, address: u32) -> InitializerTable {
        InitializerTable {
            data: Arc::clone(&self.data),
            address,
        }
    }
}

#[cfg(test)]
#[path = "tests/initializer_table.rs"]
mod tests;
