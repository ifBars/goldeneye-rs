use super::*;

impl Item {
    pub fn transform_flags_90(&self) -> u16 {
        self.transform_flags_90
    }
    pub fn rotation_mode_93(&self) -> Option<u8> {
        self.rotation_mode_93
    }

    pub(crate) fn enable_initializer_transform_flags(&mut self) -> (u16, u16) {
        let before = self.transform_flags_90;
        self.transform_flags_90 |= 0x000c;
        (before, self.transform_flags_90)
    }
    pub(crate) fn store_initializer_rotation_mode(&mut self) {
        self.rotation_mode_93 = Some(3);
    }

    /// The initializer's last stores: U8 2 at +168, then U8 0 at +169.
    pub fn store_initializer_final(&mut self) -> Result<()> {
        anyhow::ensure!(
            self.initializer_final.is_none(),
            "initializer final item bytes replay"
        );
        self.initializer_final = Some([2, 0]);
        Ok(())
    }
    pub fn initializer_final(&self) -> Option<[u8; 2]> {
        self.initializer_final
    }
}
