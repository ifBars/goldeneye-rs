//! The 16-slot button remap table resolved at input-manager construction.
//! Slot meanings are not yet identified, so slots are addressed by index.
use super::Buttons;

pub const REMAP_SLOTS: usize = 16;

/// Default internal button for each remap slot, in source order.
pub const DEFAULT_REMAP: [Buttons; REMAP_SLOTS] = [
    Buttons::A,
    Buttons::ONE_X,
    Buttons::B,
    Buttons::TWO_Y,
    Buttons::B,
    Buttons::ZR,
    Buttons::R,
    Buttons::ZL,
    Buttons::DPAD_UP,
    Buttons::TWO_Y,
    Buttons::Z,
    Buttons::Z,
    Buttons::DPAD_DOWN,
    Buttons::PLUS,
    Buttons::MINUS,
    Buttons::L,
];

/// Candidate buttons a slot may resolve to. Index 0 is the raw sentinel
/// 0xffffffff ("none").
pub const REMAP_CANDIDATES: [u32; 10] = [
    0xffff_ffff,
    0x0000_1000,
    0x0000_2000,
    0x0000_4000,
    0x0000_8000,
    0x0010_0000,
    0x0020_0000,
    0x0040_0000,
    0x0080_0000,
    0x0008_0000,
];

/// Resolves each slot to its candidate index. A slot whose button is not a
/// candidate keeps index 0, exactly as the constructor's search leaves it.
pub fn resolve_remap(slots: &[Buttons; REMAP_SLOTS]) -> [u8; REMAP_SLOTS] {
    slots.map(|button| {
        REMAP_CANDIDATES
            .iter()
            .position(|&candidate| candidate == button.bits())
            .map_or(0, |index| index as u8)
    })
}
