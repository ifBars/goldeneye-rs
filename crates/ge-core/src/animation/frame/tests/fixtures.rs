//! Test-only authored type-102 payloads (independent synthetic data).
use super::{Budget, Layout};

/// A four-frame layout with `rotations` channels and the given sparse mask.
pub(crate) fn layout(rotations: u8, translation_mask: [u32; 4]) -> Layout {
    Layout {
        frame_count: 4,
        rotation_count: rotations,
        translation_mask,
        auxiliary_count: 0,
    }
}
pub(crate) fn budget() -> Budget {
    Budget {
        scalar_records: 4096,
        keys: 8192,
        coefficients: 8192,
    }
}
/// Every scalar is one constant segment holding `value`, in decoder order
/// (translation lanes before rotation lanes for each masked bone).
pub(crate) fn constant_payload(layout: Layout, value: f32) -> Vec<u8> {
    let translations: u32 = layout.translation_mask.iter().map(|w| w.count_ones()).sum();
    let streams = (usize::from(layout.rotation_count) + translations as usize) * 3;
    let mut metadata = vec![0; 2];
    let mut floats = Vec::new();
    for _ in 0..streams {
        metadata.extend_from_slice(&1u16.to_be_bytes());
        metadata.extend_from_slice(&3u16.to_be_bytes());
        metadata.extend_from_slice(&((3u16 << 6) | 1).to_be_bytes());
        floats.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    while !metadata.len().is_multiple_of(4) {
        metadata.push(0);
    }
    let offset = metadata.len() / 4;
    metadata[..2].copy_from_slice(&(offset as u16).to_be_bytes());
    metadata.extend(floats);
    metadata
}
