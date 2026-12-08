//! The process-lifetime game owner and typed references into its inline
//! settings-slot table. Identity only: no field bytes, no numeric addresses.
//!
//! The source constructs one game object during boot and never replaces it.
//! Player initializers store the address of its first settings slot without
//! reading it. The host keeps that store as a typed reference to this owner,
//! so no address, default word or unrelated session identity is invented.
use anyhow::{Result, ensure};
use std::num::NonZeroU64;

/// Number of inline settings slots in the source table.
pub const SETTINGS_SLOTS: u8 = 8;

/// How the host established the owner. A reconstructed host never claims
/// the source boot constructor's other effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    SourceBootState15,
    HostReconstructed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerId(NonZeroU64);
impl OwnerId {
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// A typed reference to one inline settings slot of a specific owner epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsSlotRef {
    owner: OwnerId,
    epoch: u64,
    slot: u8,
}
impl SettingsSlotRef {
    pub fn owner(self) -> OwnerId {
        self.owner
    }
    pub fn epoch(self) -> u64 {
        self.epoch
    }
    pub fn slot(self) -> u8 {
        self.slot
    }
    pub fn visit_state_words(self, mut emit: impl FnMut(u32)) {
        emit((self.owner.get() >> 32) as u32);
        emit(self.owner.get() as u32);
        emit((self.epoch >> 32) as u32);
        emit(self.epoch as u32);
        emit(u32::from(self.slot));
    }
}

/// The one controller-lived owner. Its epoch changes only if the owner is
/// destroyed and constructed again; cancelled attempts cannot replace it.
#[derive(Debug)]
pub struct Owner {
    id: OwnerId,
    epoch: u64,
    provenance: Provenance,
}
impl Owner {
    pub fn established(id: u64, provenance: Provenance) -> Result<Self> {
        let id = NonZeroU64::new(id).ok_or_else(|| anyhow::anyhow!("game owner id is zero"))?;
        Ok(Self {
            id: OwnerId(id),
            epoch: 1,
            provenance,
        })
    }
    pub fn id(&self) -> OwnerId {
        self.id
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn provenance(&self) -> Provenance {
        self.provenance
    }
    /// Address-taking only; no slot field is read.
    pub fn settings_slot(&self, slot: u8) -> Result<SettingsSlotRef> {
        ensure!(
            slot < SETTINGS_SLOTS,
            "game settings slot is outside the inline table"
        );
        Ok(SettingsSlotRef {
            owner: self.id,
            epoch: self.epoch,
            slot,
        })
    }
    /// A consumer rejects references from another owner or an older epoch.
    pub fn validate(&self, reference: SettingsSlotRef) -> Result<()> {
        ensure!(
            reference.owner == self.id && reference.epoch == self.epoch,
            "game settings reference belongs to another owner or epoch"
        );
        Ok(())
    }
}

#[cfg(test)]
#[path = "game_global/tests.rs"]
mod tests;
