//! PlayerNew constructor suffix after its virtual initializer call.
//!
//! The source does not test the initializer's return here. It copies the
//! selected StartPoint position and rotation into the item (each followed by a
//! dirty-byte clear), queries the world zone at that new position and stores
//! its high 16 bits, applies the incoming user string, then returns the player.
//! These are owner operations only; returning does not publish the player.
pub mod name;

use crate::mission::spawn::Pose;
use anyhow::{Result, ensure};

use super::initializer_tail::Step;

/// Item region receiving one paired store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairRegion {
    /// Position lanes 0..2 at +f8.
    PositionLow,
    /// Position lanes 2..4 at +100.
    PositionHigh,
    /// Rotation lanes 0..2 at +d8.
    RotationLow,
    /// Rotation lanes 2..4 at +e0.
    RotationHigh,
}
impl PairRegion {
    pub fn offset(self) -> u16 {
        match self {
            Self::PositionLow => 0xf8,
            Self::PositionHigh => 0x100,
            Self::RotationLow => 0xd8,
            Self::RotationHigh => 0xe0,
        }
    }
}

/// Narrow effects on the actual item, world and player string owners.
pub trait Target {
    fn store_item_pair(&mut self, region: PairRegion, lanes: [u32; 2]) -> Result<()>;
    /// Item +8e = 0.
    fn clear_item_dirty(&mut self) -> Result<()>;
    /// World zone query at the new item position; returns the raw result word.
    fn query_world_zone(&mut self, position_bits: [u32; 4]) -> Result<Step<u32>>;
    /// Item +164 U16.
    fn store_item_zone(&mut self, zone: u16) -> Result<()>;
    /// Applies the retained incoming user string (80108230 with flag 0).
    fn apply_user_string(&mut self) -> Result<Step<()>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Position,
    PositionDirty,
    Rotation,
    RotationDirty,
    Zone,
    UserString,
    Returned,
    Failed,
}

#[derive(Debug)]
pub struct Pending {
    pose: Pose,
    stage: Stage,
    zone_word: Option<u32>,
    pending: Option<&'static str>,
}

impl Pending {
    /// Begins only after the initializer tail returned; the actual pose is the
    /// selected StartPoint pose captured by the creation request.
    pub fn begin(initializer_return: Option<u32>, pose: Pose) -> Result<Self> {
        ensure!(
            initializer_return.is_some(),
            "constructor tail precedes the actual initializer return"
        );
        Ok(Self {
            pose,
            stage: Stage::Position,
            zone_word: None,
            pending: None,
        })
    }

    pub fn advance(&mut self, target: &mut impl Target) -> Result<()> {
        ensure!(self.stage != Stage::Failed, "constructor tail failed");
        self.pending = None;
        let result = self.run(target);
        if result.is_err() {
            self.stage = Stage::Failed;
        }
        result
    }

    fn run(&mut self, target: &mut impl Target) -> Result<()> {
        let p = self.pose.position_bits;
        let r = self.pose.rotation_bits;
        loop {
            match self.stage {
                Stage::Position => {
                    // Source stores the low pair then the high pair.
                    target.store_item_pair(PairRegion::PositionLow, [p[0], p[1]])?;
                    target.store_item_pair(PairRegion::PositionHigh, [p[2], p[3]])?;
                    self.stage = Stage::PositionDirty;
                }
                Stage::PositionDirty => {
                    target.clear_item_dirty()?;
                    self.stage = Stage::Rotation;
                }
                Stage::Rotation => {
                    target.store_item_pair(PairRegion::RotationLow, [r[0], r[1]])?;
                    target.store_item_pair(PairRegion::RotationHigh, [r[2], r[3]])?;
                    self.stage = Stage::RotationDirty;
                }
                Stage::RotationDirty => {
                    target.clear_item_dirty()?;
                    self.stage = Stage::Zone;
                }
                Stage::Zone => {
                    let word = match self.zone_word {
                        Some(word) => word,
                        None => match target.query_world_zone(p)? {
                            Step::Done(word) => {
                                self.zone_word = Some(word);
                                word
                            }
                            Step::Pending(reason) => {
                                self.pending = Some(reason);
                                return Ok(());
                            }
                        },
                    };
                    target.store_item_zone((word >> 16) as u16)?;
                    self.stage = Stage::UserString;
                }
                Stage::UserString => match target.apply_user_string()? {
                    Step::Done(()) => self.stage = Stage::Returned,
                    Step::Pending(reason) => {
                        self.pending = Some(reason);
                        return Ok(());
                    }
                },
                Stage::Returned | Stage::Failed => return Ok(()),
            }
        }
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn zone_word(&self) -> Option<u32> {
        self.zone_word
    }
    pub fn pending(&self) -> Option<&'static str> {
        self.pending
    }
    /// True only at the actual constructor return; this still precedes the
    /// creation tail's slot, completion object and user publication.
    pub fn constructor_returned(&self) -> bool {
        self.stage == Stage::Returned
    }
    pub fn dependency(&self) -> &'static str {
        match (self.stage, self.pending) {
            (Stage::Returned, _) => "player_creation_publication",
            (Stage::Failed, _) => "player_constructor_tail_failed",
            (_, Some(reason)) => reason,
            _ => "player_constructor_tail",
        }
    }
}

#[cfg(test)]
mod tests;
