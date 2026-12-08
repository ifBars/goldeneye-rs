//! Bounded host frame cache (the role of 802e1f30's per-animation chunks).
//! It stores immutable RAW decodes keyed by the resident animation identity,
//! frame and requested mask; root bias is applied later, exactly once, by the
//! skin-context preparation. A cached entry is never residency evidence: the
//! caller supplies a key only after the source residency gate passed. The
//! cache owner is the controller's asset namespace (not an arena identity).
use super::{Budget, DecodedFrame, Layout, decode};
use anyhow::{Result, ensure};
use std::collections::VecDeque;

/// Identity of one resident animation body. `owner` is the controller asset
/// namespace this cache serves; file/reference/directory/generation identify
/// the immutable retained wrapper contents the payload came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub owner: u64,
    pub file: u32,
    pub animation: u32,
    pub directory_index: usize,
    pub generation: u32,
}
#[derive(Debug)]
struct Entry {
    key: Key,
    layout: Layout,
    frame: u32,
    mask: [u32; 4],
    decoded: DecodedFrame,
}
#[derive(Debug)]
pub struct Cache {
    owner: u64,
    capacity: usize,
    entries: VecDeque<Entry>,
    hits: u64,
    decodes: u64,
}
impl Cache {
    /// One host-retained cache per resource owner lifetime.
    pub fn from_constructor(owner: u64, capacity: usize) -> Result<Self> {
        ensure!(
            owner != 0 && capacity != 0,
            "frame cache identity or capacity is zero"
        );
        Ok(Self {
            owner,
            capacity,
            entries: VecDeque::new(),
            hits: 0,
            decodes: 0,
        })
    }
    /// Raw frame for an exact (key, frame, mask) request. A hit returns the
    /// identical earlier decode; a miss decodes the supplied payload.
    pub fn frame(
        &mut self,
        key: Key,
        layout: Layout,
        frame: u32,
        mask: [u32; 4],
        payload: &[u8],
        budget: Budget,
    ) -> Result<(DecodedFrame, bool)> {
        ensure!(key.owner == self.owner, "frame cache owner differs");
        if let Some(entry) = self
            .entries
            .iter()
            .find(|e| e.key == key && e.frame == frame && e.mask == mask)
        {
            ensure!(
                same_layout(entry.layout, layout),
                "frame cache key reused with a different animation layout"
            );
            self.hits += 1;
            return Ok((entry.decoded.clone(), true));
        }
        let decoded = decode(payload, layout, frame, mask, budget)?;
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
        }
        self.entries.try_reserve(1)?;
        self.entries.push_back(Entry {
            key,
            layout,
            frame,
            mask,
            decoded: decoded.clone(),
        });
        self.decodes += 1;
        Ok((decoded, false))
    }
    pub fn owner(&self) -> u64 {
        self.owner
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn hits(&self) -> u64 {
        self.hits
    }
    pub fn decodes(&self) -> u64 {
        self.decodes
    }
    /// Identities and counts only; decoded lanes are not fingerprinted here.
    pub fn visit_state_words(&self, mut emit: impl FnMut(u32)) {
        emit(1);
        for value in [self.owner, self.hits, self.decodes] {
            emit((value >> 32) as u32);
            emit(value as u32);
        }
        emit(self.entries.len() as u32);
        for entry in &self.entries {
            emit(entry.key.file);
            emit(entry.key.animation);
            emit(entry.key.directory_index as u32);
            emit(entry.key.generation);
            emit(entry.frame);
            for word in entry.mask {
                emit(word);
            }
        }
    }
}

fn same_layout(a: Layout, b: Layout) -> bool {
    a.frame_count == b.frame_count
        && a.rotation_count == b.rotation_count
        && a.translation_mask == b.translation_mask
        && a.auxiliary_count == b.auxiliary_count
}

#[cfg(test)]
#[path = "cache/tests.rs"]
mod tests;
