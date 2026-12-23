//! StartPoint virtual +0x2c (0x8003f1a0), run by the phase-21 binding after it
//! linked the trigger and the player's item to each other.
use anyhow::Result;

use super::Step;

/// Trigger words the virtual reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartPointFields {
    /// +0x64: serialized property mask.
    pub mask: u32,
    /// +0x68: runtime header flags.
    pub flags: u32,
    /// +0x9c: numeric 1.
    pub numeric1: u32,
    /// +0xb0: numeric 6, an optional animation identity.
    pub numeric6: u32,
}

/// Property bit whose animator receives event 0x100.
pub const ANIMATOR_PROPERTY: u32 = 0x0400_0000;

pub trait StartPointTarget {
    /// 0x803acee0(animator, 0x100) when the trigger has an animator.
    fn animator_event_100(&mut self) -> Result<Step<()>>;
    /// The linked item's handler is a PlayerNew.
    fn handler_is_player(&mut self) -> Result<bool>;
    /// 0x8010ff60(player, 0).
    fn call_8010ff60(&mut self) -> Result<Step<()>>;
    /// 0x80157650(player, animation).
    fn call_80157650(&mut self, animation: u32) -> Result<Step<()>>;
    /// Game owner byte +0x37c.
    fn game_byte_37c(&mut self) -> Result<u8>;
    /// Player virtual +0x138, then the game byte +0x37c clear.
    fn player_virtual_138(&mut self) -> Result<Step<()>>;
    /// Player byte +0x1030.
    fn store_player_byte_1030(&mut self, value: u8) -> Result<()>;
    /// Trigger +0x9c.
    fn store_numeric1(&mut self, value: u32) -> Result<()>;
}

fn animation_identity(word: u32) -> bool {
    word & 0xffff_0000 == 0x0900_0000 && word & 0xffff != 0
}

/// Source order. A pending call leaves every later effect unrun.
pub fn attached(fields: StartPointFields, target: &mut impl StartPointTarget) -> Result<Step<()>> {
    macro_rules! step {
        ($call:expr) => {
            if let Step::Pending(reason) = $call? {
                return Ok(Step::Pending(reason));
            }
        };
    }
    if fields.mask & ANIMATOR_PROPERTY != 0 {
        step!(target.animator_event_100());
    }
    if !target.handler_is_player()? {
        target.store_numeric1(fields.numeric1 | 0x2000_0000)?;
        return Ok(Step::Done(()));
    }
    if fields.numeric1 & 4 == 0 && fields.numeric1 & 8 != 0 {
        step!(target.call_8010ff60());
    }
    if animation_identity(fields.numeric6) {
        step!(target.call_80157650(fields.numeric6));
    }
    if target.game_byte_37c()? != 0 {
        step!(target.player_virtual_138());
    }
    target.store_player_byte_1030(u8::from(fields.numeric1 & 1 != 0))?;
    let mut numeric1 = fields.numeric1;
    if fields.flags & 2 != 0 {
        numeric1 |= 0x8000_0000;
    }
    target.store_numeric1(numeric1 | 0x2000_0000)?;
    Ok(Step::Done(()))
}

#[cfg(test)]
mod tests;
