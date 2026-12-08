//! Static geo-file manager rules for the operations the player initializer
//! reaches: ReleaseFileObject and the deferred object association record.
//!
//! The source manager is one process-lifetime object. A level bind releases and
//! frees every file node but leaves the association list alone. ReleaseFileObject
//! first searches the node list by file key; without a node it prints its
//! "file which isn't loaded" diagnostic and returns without other effects. A
//! present node reaches file-policy and section-state transitions that are not
//! reconstructed, so that path stays a named pending dependency. The association
//! operation appends a 16-byte record holding the file and resolved section key
//! at the list tail only when wrapper, body, descriptor and section all resolve.
//!
//! Nodes here carry identity and the reached registration site only. Load state,
//! flags and per-section records are not modelled, and none is fabricated.
use anyhow::{Result, ensure};

pub use crate::mission::player::constructor::initializer_tail::Step;

/// The file the player initializer releases from and associates with.
pub const PLAYER_FILE: u32 = 0x0102_0019;
/// A release that found a registered node needs the unreconstructed policy.
pub const REGISTERED_RELEASE_DEPENDENCY: &str = "geo_files_release_registered_file";

/// Bounded host storage; the source lists are unbounded heap lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub nodes: usize,
    pub associations: usize,
}

/// Where a reached GetFile registration came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    /// A post-trigger GetFileObject request (its inner GetFile), by ordinal.
    PostTriggerObject { ordinal: u8 },
    /// The third-person visual row's GetFile in the player component helper.
    PlayerVisual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub file: u32,
    pub site: Site,
}

/// Outcome of one ReleaseFileObject call that returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// No node for the file: diagnostic print, then return.
    FileNotLoaded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Association {
    pub file: u32,
    pub section_key: u32,
}

#[derive(Debug)]
pub struct Manager {
    budget: Budget,
    level_bind: Option<u64>,
    level_binds: u32,
    nodes: Vec<Node>,
    associations: Vec<Association>,
    not_loaded_releases: usize,
    absent_associations: usize,
}

impl Manager {
    /// The boot object: no nodes, no associations and no level bind yet.
    pub fn from_boot(budget: Budget) -> Self {
        Self {
            budget,
            level_bind: None,
            level_binds: 0,
            nodes: Vec::new(),
            associations: Vec::new(),
            not_loaded_releases: 0,
            absent_associations: 0,
        }
    }

    /// The level bind's clear-all for `attempt`, followed by the GetFile
    /// registrations that attempt reached, in source order. GetFile reuses an
    /// existing node for the same file. Repeating the same attempt must supply
    /// the same registrations and changes nothing.
    pub fn bind_level(&mut self, attempt: u64, reached: &[Node]) -> Result<()> {
        ensure!(attempt != 0, "geo-file level bind attempt is zero");
        let mut nodes: Vec<Node> = Vec::new();
        for node in reached {
            ensure!(
                node.file >> 24 == 1,
                "geo-file registration requires a file key"
            );
            if !nodes.iter().any(|n| n.file == node.file) {
                ensure!(nodes.len() < self.budget.nodes, "geo-file node budget");
                nodes.push(*node);
            }
        }
        if self.level_bind == Some(attempt) {
            ensure!(
                self.nodes == nodes,
                "geo-file registrations changed within one level bind"
            );
            return Ok(());
        }
        // Clear-all frees nodes only; association records survive it.
        self.nodes = nodes;
        self.level_bind = Some(attempt);
        self.level_binds = self.level_binds.saturating_add(1);
        Ok(())
    }

    /// ReleaseFileObject(file, object). Requires the current level bind.
    pub fn release_object(
        &mut self,
        attempt: u64,
        file: u32,
        _object: u32,
    ) -> Result<Step<Release>> {
        ensure!(
            self.level_bind == Some(attempt),
            "geo-file release precedes its level bind"
        );
        if self.nodes.iter().any(|n| n.file == file) {
            return Ok(Step::Pending(REGISTERED_RELEASE_DEPENDENCY));
        }
        self.not_loaded_releases += 1;
        Ok(Step::Done(Release::FileNotLoaded))
    }

    /// Object association for an already resolved section key. `None` is a
    /// genuine absent wrapper, body, descriptor or section: no allocation.
    /// Returns the appended record's index.
    pub fn associate(
        &mut self,
        attempt: u64,
        file: u32,
        section_key: Option<u32>,
    ) -> Result<Option<usize>> {
        ensure!(
            self.level_bind == Some(attempt),
            "geo-file association precedes its level bind"
        );
        let Some(section_key) = section_key else {
            self.absent_associations += 1;
            return Ok(None);
        };
        ensure!(
            self.associations.len() < self.budget.associations,
            "geo-file association budget"
        );
        self.associations.push(Association { file, section_key });
        Ok(Some(self.associations.len() - 1))
    }

    pub fn level_bind(&self) -> Option<u64> {
        self.level_bind
    }
    pub fn level_binds(&self) -> u32 {
        self.level_binds
    }
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn associations(&self) -> &[Association] {
        &self.associations
    }
    pub fn not_loaded_releases(&self) -> usize {
        self.not_loaded_releases
    }
    pub fn absent_associations(&self) -> usize {
        self.absent_associations
    }
}

#[cfg(test)]
mod tests;
