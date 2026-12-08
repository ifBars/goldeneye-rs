//! Lazy checked facts of one logically resident animation body. Every reader
//! addresses only its own field inside the retained base; none preflights frame
//! payload bytes, other channels or later descriptors. Words stay raw.
use super::*;

/// Shape of the compressed payload, as `frame::Layout` needs it. These raw asset
/// words deliberately do not implement Serialize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationLayout {
    pub frame_count: u16,
    pub rotation_channels: u8,
    pub translation_channels: u8,
    pub auxiliary_channels: u16,
    pub translation_mask: [u32; 4],
}

impl<'a> LiveBody<'a> {
    fn field(self, offset: usize) -> Result<usize> {
        self.address
            .checked_add(offset)
            .context("animation body field address overflow")
    }
    /// Body +0x10; the frame format is its high half masked by the caller.
    pub fn format_word(self) -> Result<u32> {
        Bytes(self.data).u32(self.field(0x10)?)
    }
    /// Body +0x1a.
    pub fn self_index(self) -> Result<u16> {
        Bytes(self.data).u16(self.field(0x1a)?)
    }
    /// Body +0x28 and +0x2c: the alternate-animation wrapper and reference.
    pub fn alternate_wrapper(self) -> Result<u32> {
        Bytes(self.data).u32(self.field(0x28)?)
    }
    pub fn alternate_reference(self) -> Result<u32> {
        Bytes(self.data).u32(self.field(0x2c)?)
    }
    /// Body +0x80, the word the consumer tests before auxiliary channels.
    pub fn auxiliary_word(self) -> Result<u32> {
        Bytes(self.data).u32(self.field(0x80)?)
    }
    /// Raw XYZ root bias at +0x8c, never mutated here.
    pub fn root_bias_bits(self) -> Result<[u32; 3]> {
        let at = self.field(0x8c)?;
        let b = Bytes(self.data);
        Ok([b.u32(at)?, b.u32(at + 4)?, b.u32(at + 8)?])
    }
    /// Frame count, channel counts and sparse translation mask. The mask must
    /// name exactly the declared translation channels, all below the rotation
    /// count; the compressed payload itself is not read.
    pub fn layout(self) -> Result<AnimationLayout> {
        let b = Bytes(self.data);
        let rotation_channels = b.u8(self.field(0x14)?)?;
        let translation_channels = b.u8(self.field(0x15)?)?;
        let auxiliary_channels = b.u16(self.field(0x16)?)?;
        ensure!(
            rotation_channels <= 128,
            "animation rotation channels exceed the supported representation"
        );
        let mut translation_mask = [0; 4];
        for (i, word) in translation_mask.iter_mut().enumerate() {
            *word = b.u32(self.field(0x60 + 4 * i)?)?;
        }
        let count: u32 = translation_mask.iter().map(|w| w.count_ones()).sum();
        ensure!(
            count == u32::from(translation_channels),
            "animation translation mask count differs"
        );
        for bone in u16::from(rotation_channels)..128 {
            ensure!(
                translation_mask[usize::from(bone / 32)] & (1 << (bone % 32)) == 0,
                "animation translation bone exceeds rotation channels"
            );
        }
        Ok(AnimationLayout {
            frame_count: self.frame_count()?,
            rotation_channels,
            translation_channels,
            auxiliary_channels,
            translation_mask,
        })
    }
    /// Descriptor word +0x1c: the optional same-wrapper skin reference
    /// (`0xffffffff` selects the bound secondary skin). Not a host pointer.
    pub fn skin_reference_raw(self) -> Result<u32> {
        ensure!(
            self.descriptor != 0,
            "animation descriptor is unavailable for this body"
        );
        Bytes(self.data).u32(
            self.descriptor
                .checked_add(0x1c)
                .context("animation descriptor field overflow")?,
        )
    }
    /// The compressed payload span of this resident animation, bounded to the
    /// logically resident base. A span reaching the cached tail is an error: tail
    /// bytes never prove residency.
    pub fn payload(self) -> Result<&'a [u8]> {
        ensure!(
            self.descriptor != 0,
            "animation descriptor is unavailable for this body"
        );
        let b = Bytes(self.data);
        let address = b.u32(
            self.descriptor
                .checked_add(0x10)
                .context("animation payload field overflow")?,
        )? as usize;
        let bytes = b.u32(
            self.descriptor
                .checked_add(0x18)
                .context("animation payload field overflow")?,
        )? as usize;
        b.range(address, bytes)
            .context("animation payload is outside the logically resident base")
    }
}

#[cfg(test)]
#[path = "facts/tests.rs"]
mod tests;
