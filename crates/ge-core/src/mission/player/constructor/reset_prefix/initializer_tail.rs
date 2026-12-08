//! Narrow derived stores reached by the initializer suffix after preload.
//! Each writes only its own source width; neighbouring bytes keep their state.
use super::*;

impl PendingReset {
    fn require_initializer_tail(&self) -> Result<()> {
        ensure!(
            self.stage == Stage::Complete,
            "initializer suffix requires the actual completed derived reset"
        );
        Ok(())
    }
    /// The predicate's true branch stores the F32 literal 1.0 at +d08.
    pub fn store_initializer_d08(&mut self) -> Result<()> {
        self.require_initializer_tail()?;
        self.word_store(0xd08, 1f32.to_bits());
        Ok(())
    }
    /// Two paired-single stores per vector: lanes [MAX, MAX] then [MAX, +0].
    pub fn store_initializer_vector(&mut self, index: usize, lanes: [u32; 4]) -> Result<()> {
        self.require_initializer_tail()?;
        ensure!(index < 3, "initializer default vector is outside the three");
        let base = 0x1100 + 0x10 * index as u16;
        for (lane, bits) in lanes.into_iter().enumerate() {
            self.word_store(base + 4 * lane as u16, bits);
        }
        Ok(())
    }
    /// Derived markers: U8 at +1130, U32 at +1134 and +114c.
    pub fn store_initializer_marker(&mut self, offset: u16, value: u32) -> Result<()> {
        self.require_initializer_tail()?;
        match offset {
            0x1130 => {
                ensure!(value <= 0xff, "initializer byte marker is wider than U8");
                self.bytes.insert(offset, value as u8);
            }
            0x1134 | 0x114c => self.word_store(offset, value),
            _ => anyhow::bail!("initializer marker offset is not a derived source store"),
        }
        Ok(())
    }
    /// The selected key is stored before its manager association.
    pub fn store_initializer_selection(&mut self, selection: usize, key: u32) -> Result<()> {
        self.require_initializer_tail()?;
        ensure!(selection < 5, "initializer selection is outside the five");
        self.word_store(0x1138 + 4 * selection as u16, key);
        Ok(())
    }
}
