//! The 0x50-byte contact record consumed by the classifier and resolver, and
//! the current-triangle source both of them re-read.
use crate::collision::result_binding::BoundContact;
use crate::movement::math::{self, Vec4};
use anyhow::{Result, ensure};

/// Resolver flag byte +0x4e.
pub const ENABLED: u8 = 0x01;
pub const FLOOR: u8 = 0x02;
pub const CALLBACK_DONE: u8 = 0x04;
pub const EXCLUDED: u8 = 0x08;
pub const CEILING: u8 = 0x10;
pub const NO_VERTICAL: u8 = 0x20;
pub const INSIDE_COLUMN: u8 = 0x40;

/// Triangle flag word +0x48 bits read by the gather.
pub const TRIANGLE_SPECIAL: u16 = 0x2;
pub const TRIANGLE_DOUBLE_SIDED: u16 = 0x100;
pub const TRIANGLE_STEEP_MASK: u16 = 0x78;

#[derive(Debug, Clone, PartialEq)]
pub struct ContactRecord {
    /// +0x0 stored (already transformed) triangle normal.
    pub normal: Vec4,
    /// +0x10 / +0x20
    pub witness_a: Vec4,
    pub witness_b: Vec4,
    /// +0x30..+0x38
    pub position_indices: [u32; 3],
    /// +0x3c opaque collected-record identity.
    pub collected_record_key: u32,
    /// +0x40
    pub depth: f32,
    /// +0x44
    pub first_corner_key: u32,
    /// +0x48 / +0x4a
    pub triangle_flags_raw: u16,
    pub material_raw: u16,
    /// +0x4c
    pub shape_index: u8,
    /// +0x4d: written zero by the append stage; nonzero flips the classifier's
    /// normal.
    pub byte_4d: u8,
    /// +0x4e resolver flags (reset by the classifier).
    pub flags: u8,
}

impl ContactRecord {
    /// Maps a bound mesh contact (the existing type-three path) to its record
    /// layout. `BoundContact::flags_raw` is the append stage's +0x4d byte.
    pub fn from_bound(contact: &BoundContact) -> Self {
        Self {
            normal: contact.normal,
            witness_a: contact.witness_a,
            witness_b: contact.witness_b,
            position_indices: contact.position_indices,
            collected_record_key: contact.collected_record_key,
            depth: contact.depth,
            first_corner_key: contact.first_corner_key,
            triangle_flags_raw: contact.triangle_flags_raw,
            material_raw: contact.material_raw,
            shape_index: contact.query_shape_index,
            byte_4d: contact.flags_raw,
            flags: 0,
        }
    }
}

/// A record's triangle re-read at resolve time: current mesh-local corners
/// (dynamic position contexts go through the mesh's lock/unlock virtuals,
/// static ones through mesh +0x5c) and the collected record's matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecordTriangle {
    pub record_matrix: [f32; 16],
    pub corners: [[f32; 3]; 3],
}

impl RecordTriangle {
    /// Corners with W=1 through the record matrix (paired column order).
    pub fn world_corners(&self) -> Result<[Vec4; 3]> {
        let corners = self
            .corners
            .map(|c| math::transform(&self.record_matrix, [c[0], c[1], c[2], 1.]));
        ensure!(
            corners.iter().flatten().all(|v| v.is_finite()),
            "nonfinite current contact triangle"
        );
        Ok(corners)
    }
}

/// Supplies current geometry for a record. Errors are host/corruption errors;
/// a missing triangle is never treated as an absent contact.
pub trait TriangleSource {
    fn triangle(&mut self, record: &ContactRecord) -> Result<RecordTriangle>;
}

/// `(B - A)` with W cleared, normalized only above 1e-7 squared length using
/// the paired (z²+x²) + (w²+y²) sum and one Newton step.
pub(super) fn separation_direction(record: &ContactRecord) -> Vec4 {
    let a = record.witness_a;
    let b = record.witness_b;
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2], 0.];
    let squared = v[2].mul_add(v[2], v[0] * v[0]) + v[3].mul_add(v[3], v[1] * v[1]);
    if squared > NORMALIZE_EPSILON {
        math::scale(v, math::newton_rsqrt(squared))
    } else {
        v
    }
}

pub(super) const NORMALIZE_EPSILON: f32 = f32::from_bits(0x33d6_bf95); // 1e-7
