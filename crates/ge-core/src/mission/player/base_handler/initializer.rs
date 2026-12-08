use super::*;

impl Owner {
    /// These six literal stores occur after the outer component helper returns.
    /// No old scalar is read and no surrounding fields are cleared.
    pub(crate) fn initialize_post_component_scalars(&mut self) -> Result<()> {
        self.require(Stage::VirtualBasicComplete)?;
        for (offset, bits) in [
            (0x758, 0),
            (0x75c, 0),
            (0x760, 0x4300_0000),
            (0x768, f32::MAX.to_bits()),
            (0x6b8, 0),
            (0x6dc, 0),
        ] {
            self.w(offset, bits);
        }
        Ok(())
    }

    /// 8012f7cc stores the address of the game owner's first settings slot.
    /// The earlier numeric +94 word is replaced; numeric reads now fail.
    pub fn bind_initializer_game_settings(
        &mut self,
        reference: super::super::game_global::SettingsSlotRef,
    ) -> Result<()> {
        self.require(Stage::VirtualBasicComplete)?;
        ensure!(
            self.game_settings.is_none(),
            "initializer +94 binding replays"
        );
        self.words.remove(&0x94);
        self.game_settings = Some(reference);
        Ok(())
    }
    pub fn game_settings(&self) -> Option<super::super::game_global::SettingsSlotRef> {
        self.game_settings
    }
    /// Literal U32 0x1ef at +1bc, after the shared state-cache reset.
    pub fn store_initializer_1bc(&mut self) -> Result<()> {
        self.require(Stage::VirtualBasicComplete)?;
        self.w(0x1bc, 0x1ef);
        Ok(())
    }
    /// The first ordered marker: U8 1 at +618. Adjacent bytes stay as they are.
    pub fn store_initializer_618(&mut self) -> Result<()> {
        self.require(Stage::VirtualBasicComplete)?;
        self.b(0x618, 1);
        Ok(())
    }
}
