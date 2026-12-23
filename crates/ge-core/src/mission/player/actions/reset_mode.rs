//! 8010d4f0's invocation through 80132e00: the standing action with scalar 1,
//! dispatched over whatever the reset action left in the slots.
use super::*;
use crate::animation::dispatch::Fallback;

/// A secondary history that 8014bd80, 8014bdc0, 8014be60 or 8014be30 accepts
/// suppresses the closing reset action.
pub fn keeps_reset_action(secondary: u32, alternate: u8) -> bool {
    matches!(
        secondary,
        0x0900_0a17..=0x0900_0a18
            | 0x0900_05db
            | 0x0900_0c3d
            | 0x0900_07b0..=0x0900_07b1
            | 0x0900_0769
            | 0x0900_076d
            | 0x0900_0c1a
            | 0x0900_0b7b
            | 0x0900_0c16..=0x0900_0c18
            | 0x0900_0a8b..=0x0900_0a8c
    ) || (secondary == 0x0900_0b7a && alternate == 0)
}

impl Pending {
    /// The standing action and its scalar, after the reset stored +704 = 2.
    pub fn begin_reset_mode(base: &base_handler::Owner, reset: &mut PendingReset) -> Result<Self> {
        let generic = reset.select_mode_direction(base)?;
        Ok(Self::with_request(base.player(), generic, 1f32.to_bits()))
    }

    /// 80133120's standing case before its setter. A nonzero scalar outside the
    /// paired modes captures no control: it reads slot two's position and picks
    /// the fallback from that slot's weight.
    pub fn enter_reset_mode(
        &mut self,
        preparation: &Preparation,
        reset: &PendingReset,
        fallback: &mut Fallback,
    ) -> Result<()> {
        ensure!(
            self.stage == Stage::AwaitingThirdPersonDispatch
                && reset.player() == self.player
                && matches!(self.generic, 0x0900_071e..=0x0900_0721)
                && f32::from_bits(self.parameter_bits) != 0.0,
            "standing action entry order, player or case differs"
        );
        let primary = reset
            .word(0x70c)
            .context("standing action primary history unknown")?;
        ensure!(
            !matches!(primary, 0x0900_0cf7..=0x0900_0cf8),
            "paired standing action requires the capture helper"
        );
        let receiver = self
            .components
            .context("standing action components are absent")?[1];
        fallback.store(0x0900_000b)?;
        let position = preparation.mode_animation_position(receiver, 2)?;
        self.dispatch = Some(ThirdPersonDispatch::new(position.bits));
        let weight = preparation
            .mode_animator(receiver)?
            .layers()
            .context("standing action layers absent")?
            .slots()[2]
            .weight_bits();
        fallback.store(if f32::from_bits(weight) > 0.1 {
            0x0900_065e
        } else {
            0x0900_06c0
        })?;
        self.fallback = Some(fallback.value()?);
        self.fallback_writes = Some(fallback.writes());
        self.stage = Stage::AwaitingThirdPersonSelector;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
