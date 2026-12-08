//! Host providers and owner snapshots reached by the class-four sampler.
use super::super::position;
use crate::animation::{context::SkinKey, frame};
use anyhow::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Residency {
    Resident,
    /// Source NULL: the callback returns 0.
    Absent,
    Pending,
}
/// A retained skin wrapper/reference pair (never an address).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkinPair {
    pub file: u32,
    pub reference: u32,
}
/// Checked lazy facts of one RESIDENT animation body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationFacts {
    /// body+0xe frame count.
    pub frames: u16,
    /// body+0x10; format bits are its high half & 0x7f00.
    pub word10: u32,
    /// body+0x1a.
    pub self_index: u16,
    /// body+0x28 / +0x2c partner animation wrapper and reference.
    pub partner_wrapper: u32,
    pub partner_reference: u32,
    /// descriptor+0x1c; all ones selects the bound secondary skin.
    pub skin_reference: u32,
    pub rotation_count: u8,
    pub translation_mask: [u32; 4],
    /// Layout auxiliary channel count (body+0x16), decoded per frame.
    pub auxiliary_count: u16,
    /// body+0x80: the consumer's auxiliary word, checked after its locals and
    /// written mask (80334c34). Distinct from the channel count above.
    pub auxiliary_word: u32,
    /// body+0x8c/+0x90/+0x94.
    pub root_bias_bits: [u32; 3],
}
impl AnimationFacts {
    pub(super) fn layout(&self) -> frame::Layout {
        frame::Layout {
            frame_count: self.frames,
            rotation_count: self.rotation_count,
            translation_mask: self.translation_mask,
            auxiliary_count: self.auxiliary_count,
        }
    }
}
/// Skin body+0x44 fallback translations of one resolved skin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinVectors {
    pub key: SkinKey,
    pub vectors: Vec<[u32; 4]>,
    pub auxiliary_count: u32,
}
/// Host-defined work bounds (not source constants).
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub frame: frame::Budget,
    pub keys: usize,
    pub bones: usize,
}
/// Same retained owners as the script and skin adapters. Every method is
/// called only when the source reaches it; errors are never "missing".
pub trait ClipSource {
    fn budget(&self) -> Budget;
    /// child+0x0c wrapper +0x24 (the script file's loaded data).
    fn wrapper(&mut self, file: u32) -> Result<Residency>;
    fn generation(&mut self, file: u32) -> Result<Option<u32>>;
    fn resolve(&mut self, file: u32, reference: u32) -> Result<Option<position::Binding>>;
    fn body(&mut self, file: u32, binding: position::Binding) -> Result<position::Body>;
    fn animation(&mut self, file: u32, binding: position::Binding) -> Result<AnimationFacts>;
    fn payload(&mut self, file: u32, binding: position::Binding) -> Result<&[u8]>;
    /// Known(None) is the source NULL skin; Unknown pauses.
    fn skin(
        &mut self,
        pair: SkinPair,
    ) -> Result<crate::animation::scratch::evaluation::Read<Option<SkinVectors>>>;
}
/// The animator's actual skeleton at invocation (Animator+0x114).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkeletonView {
    pub primary: SkinPair,
    pub secondary: Option<SkinPair>,
    pub bones: usize,
    pub auxiliary_words: usize,
}
