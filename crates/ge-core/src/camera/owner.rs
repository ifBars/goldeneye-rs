//! Owner item world matrix (0x803012d0 over 0x80301960) for an item with no
//! parent and no attachment bits, as the eye producer reads it.
//!
//! The source builds the rotation from the item's own Euler order byte, scales
//! its columns when any scale lane differs from one by 0.001 or more, writes
//! the position into the translation column and multiplies the parent matrix,
//! which is the identity at the root. Parent chains and attachment matrices are
//! not reconstructed.
use super::CameraUnresolved;
use crate::animation::rotation::{euler_order3_matrix, euler_order4_matrix};

/// Item +0x8c bits read by 0x80301960.
const USE_OWN_TRANSFORM: u8 = 1;
const APPLY_SCALE: u8 = 2;
const ATTACHED: u8 = 0x0c;
const SCALE_TOLERANCE: f32 = 0.001;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemTransform {
    /// +0x8c.
    pub flags: u8,
    /// +0x93 Euler order.
    pub rotation_order: u8,
    /// +0xd8.
    pub rotation: [f32; 4],
    /// +0xe8.
    pub scale: [f32; 4],
    /// +0xf8.
    pub position: [f32; 4],
}

/// Column-major world matrix of a root item. Orders other than three and four,
/// attached items and items that copy their parent stay unresolved.
pub fn root_item_matrix(item: &ItemTransform) -> Result<[f32; 16], CameraUnresolved> {
    if item.flags & USE_OWN_TRANSFORM == 0 || item.flags & ATTACHED != 0 {
        return Err(CameraUnresolved::ItemTransform("attached item transform"));
    }
    let mut matrix = match item.rotation_order {
        3 => euler_order3_matrix(item.rotation),
        4 => euler_order4_matrix(item.rotation),
        _ => return Err(CameraUnresolved::ItemTransform("item Euler order")),
    }
    .map_err(|_| CameraUnresolved::NonFinite("item rotation"))?;
    let scaled = item.flags & APPLY_SCALE != 0
        && item.scale.iter().any(|lane| {
            // `fcmpo ...; bge`: an unordered difference also applies the scale.
            !matches!(
                (lane - 1.0).abs().partial_cmp(&SCALE_TOLERANCE),
                Some(std::cmp::Ordering::Less)
            )
        });
    if scaled {
        for column in 0..3 {
            for row in 0..4 {
                matrix[column * 4 + row] *= item.scale[column];
            }
        }
    }
    matrix[12..15].copy_from_slice(&item.position[..3]);
    matrix[15] = 1.0;
    if matrix.iter().all(|value| value.is_finite()) {
        Ok(matrix)
    } else {
        Err(CameraUnresolved::NonFinite("item world matrix"))
    }
}

#[cfg(test)]
mod tests;
