//! 8012ba20: the initializer's shared state-cache reset on the retained Array64.
use super::*;

const STATE_ROWS: usize = 64;
const STATE_STRIDE: usize = 0x36c;

impl Shared {
    /// Zeroes exactly the 0xdb00-byte payload, then writes each row's U8 0 at
    /// +0 and U8 0xff at +1 in row order. The 16-byte array header and the
    /// other allocations are untouched. Reaching this store is the proof that
    /// every payload byte is initialized.
    pub fn reset_player_state_cache(&mut self, lease: Lease) -> Result<()> {
        let allocation = self.preload_allocation_mut(lease, Kind::Array64)?;
        let bytes = STATE_ROWS * STATE_STRIDE;
        ensure!(
            allocation.payload_bytes() == bytes,
            "state-cache payload size differs from the source memset"
        );
        let mut zeros = Vec::new();
        zeros
            .try_reserve_exact(bytes)
            .context("allocating the state-cache memset")?;
        zeros.resize(bytes, 0);
        allocation.put_payload(0, &zeros)?;
        for row in 0..STATE_ROWS {
            let offset = row * STATE_STRIDE;
            allocation.put_payload_byte(offset, 0)?;
            allocation.put_payload_byte(offset + 1, u8::MAX)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/state_cache.rs"]
mod tests;
