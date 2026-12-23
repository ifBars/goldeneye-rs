//! Owned completion object from the fresh type-4 player interface. This is
//! semantic local storage, not a native allocator or SDK record handle.
use anyhow::{Result, ensure};

use crate::mission::player::identity::{CompletionId, PlayerId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnedCompletion {
    id: CompletionId,
    player: PlayerId,
    kind: u32,
    // The object starts clean, then the linked embedded interface sends 1.
    dirty_mask: u32,
    status_bytes: [u8; 8],
}

impl OwnedCompletion {
    pub(super) fn new(player: PlayerId, kind: u32) -> Result<Self> {
        ensure!(kind == 4, "unsupported completion-interface kind");
        Ok(Self {
            id: CompletionId::new(player.get())?,
            player,
            kind,
            dirty_mask: 0,
            status_bytes: [1; 8],
        })
    }

    pub(super) fn notify_linked(&mut self) {
        self.dirty_mask |= 1;
    }

    /// 803f3150: OR into the object's dirty word through the linked interface.
    pub fn mark_dirty(&mut self, mask: u32) {
        self.dirty_mask |= mask;
    }

    pub const fn id(self) -> CompletionId {
        self.id
    }
    pub const fn player(self) -> PlayerId {
        self.player
    }
    pub const fn kind(self) -> u32 {
        self.kind
    }
    pub const fn dirty_mask(self) -> u32 {
        self.dirty_mask
    }
    pub const fn status_bytes(self) -> [u8; 8] {
        self.status_bytes
    }
}
