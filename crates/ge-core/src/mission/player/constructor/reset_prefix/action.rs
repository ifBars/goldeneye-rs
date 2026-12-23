use super::*;
use anyhow::Context;
impl PendingReset {
    pub(crate) fn store_action_history(
        &mut self,
        player: super::PlayerId,
        offset: u16,
        value: u32,
    ) -> Result<()> {
        ensure!(
            self.stage == Stage::Complete
                && self.player == player
                && matches!(offset, 0x70c | 0x710 | 0x714 | 0x718),
            "action history owner, reset or field differs"
        );
        self.word_store(offset, value);
        Ok(())
    }
    pub(crate) fn begin_fresh_action(&mut self, base: &base_handler::Owner) -> Result<u32> {
        ensure!(
            self.stage == Stage::Complete && self.player == base.player(),
            "initial action requires the same completed reset owner"
        );
        ensure!(
            self.byte(0xe59) == Some(0) && base.word(0x704) == Some(0),
            "initial action requires the captured fresh default handler branch"
        );
        ensure!(
            self.byte(0xc54) == Some(0) && self.word(0x9a4) == Some(0),
            "initial action needs its actual fresh selector inputs"
        );
        // With c54 zero, d00/d01 are not read. A fresh zero heading selects
        // direction -1 and stores it before the caller's component searches.
        self.bytes.insert(0xc7c, 0xff);
        Ok(standing_action(false, false, false))
    }

    /// 8010d2a0 with 8010d4f0's arguments: the standing action for the current
    /// heading blend at +9a4. A nonzero direction is stored at +c7c.
    pub(crate) fn select_mode_direction(&mut self, base: &base_handler::Owner) -> Result<u32> {
        ensure!(
            self.stage == Stage::Complete && self.player == base.player(),
            "mode direction requires the same completed reset owner"
        );
        ensure!(
            self.byte(0xe59) == Some(0) && base.word(0x704) == Some(2),
            "mode direction requires the reset default handler branch"
        );
        let aiming = self.byte(0xc54).context("mode aim flag unknown")? != 0;
        let paired = aiming
            && self.byte(0xd00).context("mode alternate flag unknown")? != 0
            && self.byte(0xd01).context("mode paired flag unknown")? != 0;
        let blend = f32::from_bits(self.word(0x9a4).context("mode heading blend unknown")?);
        let measured = direction(blend);
        if measured != 0 {
            self.bytes.insert(0xc7c, measured as u8);
        }
        let stored = self.byte(0xc7c).context("mode direction unknown")? as i8;
        Ok(standing_action(stored > 0, aiming, paired))
    }
}

/// The two overlapping bands of 8010d2a0; 0 keeps the stored direction. An
/// unordered blend takes neither, so a negated range test would be wrong.
#[allow(clippy::manual_range_contains)]
fn direction(blend: f32) -> i8 {
    if blend > 0.33 && blend < 0.82 {
        1
    } else if blend < 0.34 || blend > 0.83 {
        -1
    } else {
        0
    }
}

fn standing_action(forward: bool, aiming: bool, paired: bool) -> u32 {
    match (paired, aiming, forward) {
        (true, _, true) => 0x0900_0cf7,
        (true, _, false) => 0x0900_0cf8,
        (false, false, true) => 0x0900_071e,
        (false, false, false) => 0x0900_071f,
        (false, true, true) => 0x0900_0721,
        (false, true, false) => 0x0900_0720,
    }
}

#[cfg(test)]
mod tests;
