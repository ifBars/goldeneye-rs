//! PlayerNew eye producer (virtual +0x178, 0x80137cf0) first-person branch
//! and its lazy cache reader (0x801048d0).
//!
//! The producer writes the player's eye (+0x5b4), target (+0x5c4) and up
//! (+0x5d4) caches in world space:
//!
//! - eye: translation row of `boneFull * ownerWorld`, where `boneFull` is the
//!   requested camera bone (tag 0x0e000028) from 0x800f6b80 and `ownerWorld`
//!   comes from 0x803012d0;
//! - basis: `boneFull * E'`, where `E'` is the item's Euler rotation (order 4,
//!   0x802a54d0) with its translation x/y lanes replaced by the item position;
//! - target = eye - basis row 2, up = basis row 1, every fourth lane zero;
//! - then the view bob (0x80138be0) with right = basis row 0, up = basis row 1.
//!
//! Matrices are sixteen lanes in source memory order (row `i` at lanes
//! `4i..4i+4`, translation in lanes 12..15) and are multiplied with the same
//! ordered fused chain as `animation::transform::multiply`. The bone matrix,
//! owner world matrix and Euler matrix are supplied by owners of that evidence;
//! a missing provider is pending, never an identity or spawn-height substitute.
//! The third-person branch (byte +0xc7d clear) is not reconstructed.
use super::bob::{ViewBob, apply_view_bob};
use super::handler::PlayerViewCache;
use crate::animation::transform::multiply;
use std::fmt;

/// Owner item fields read by the producer: position +0xf8 and Euler rotation
/// +0xd8, four raw lanes each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnerItemPose {
    pub position: [f32; 4],
    pub rotation: [f32; 4],
}

/// Requested FP camera bone state, in source order: owner component
/// 0x01020016, its skeleton (+0x114), the tag 0x0e000028 binding (0x80339ae0)
/// and then the 0x800f6b80 matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraBone {
    /// No component on the owner list has descriptor id 0x01020016.
    ComponentAbsent,
    /// Component +0x114 is NULL.
    SkeletonAbsent,
    /// 0x80339ae0 returned NULL for tag 0x0e000028.
    TagUnresolved,
    /// The bone is bound but its full matrix was not produced by an owner of
    /// the actual current pose (for example a pose or cache provider pending).
    Pending(&'static str),
    /// Full requested-bone matrix (`outFull`), source memory order.
    Resolved { full_bits: [u32; 16] },
}

/// A source path that returns through 0x801388c0 without writing caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceReturn {
    NoOwnerItem,
    NoFirstPersonComponent,
    NoSkeleton,
    CameraTagUnresolved,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EyeUnresolved {
    /// Byte +0xc7d is clear: branch 0x80138304 is not reconstructed.
    ThirdPersonBranch,
    /// A required input has no owned producer yet.
    Pending(&'static str),
    /// A supplied provider reported an error.
    Provider(String),
    NonFinite,
}

impl fmt::Display for EyeUnresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ThirdPersonBranch => f.write_str("third-person eye branch is not reconstructed"),
            Self::Pending(what) => write!(f, "eye producer input pending: {what}"),
            Self::Provider(message) => write!(f, "eye producer provider failed: {message}"),
            Self::NonFinite => f.write_str("eye producer produced a non-finite cache"),
        }
    }
}

impl std::error::Error for EyeUnresolved {}

pub struct EyeInputs<'a> {
    /// Player +4; `None` is a NULL owner item.
    pub owner: Option<OwnerItemPose>,
    /// Byte +0xc7d (signed nonzero).
    pub first_person: bool,
    pub bone: CameraBone,
    /// 0x803012d0 result; `None` when its producer is not available.
    pub owner_world_bits: Option<[u32; 16]>,
    /// 0x802a54d0 with order code 4 over the item rotation lanes.
    pub euler_order4: &'a dyn Fn([f32; 4]) -> anyhow::Result<[f32; 16]>,
    pub bob: ViewBob,
}

/// Values written by one first-person production.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EyeWrites {
    /// Caches after the view bob; all fourth lanes are zero.
    pub view: PlayerViewCache,
    /// Caches before the view bob (the source stores these first).
    pub unbobbed: PlayerViewCache,
    /// `boneFull * ownerWorld` (eye source), source memory order.
    pub bone_world_bits: [u32; 16],
    /// `boneFull * E'` passed to the view bob, source memory order.
    pub basis_bits: [u32; 16],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EyeProduction {
    Written(EyeWrites),
    Returned(SourceReturn),
}

fn row3(m: &[u32; 16], row: usize) -> [f32; 3] {
    [
        f32::from_bits(m[row * 4]),
        f32::from_bits(m[row * 4 + 1]),
        f32::from_bits(m[row * 4 + 2]),
    ]
}

/// One call of 0x80137cf0.
pub fn produce_eye(inputs: &EyeInputs<'_>) -> Result<EyeProduction, EyeUnresolved> {
    let Some(owner) = inputs.owner else {
        return Ok(EyeProduction::Returned(SourceReturn::NoOwnerItem));
    };
    if !inputs.first_person {
        return Err(EyeUnresolved::ThirdPersonBranch);
    }
    let full = match inputs.bone {
        CameraBone::ComponentAbsent => {
            return Ok(EyeProduction::Returned(
                SourceReturn::NoFirstPersonComponent,
            ));
        }
        CameraBone::SkeletonAbsent => {
            return Ok(EyeProduction::Returned(SourceReturn::NoSkeleton));
        }
        CameraBone::TagUnresolved => {
            return Ok(EyeProduction::Returned(SourceReturn::CameraTagUnresolved));
        }
        CameraBone::Pending(what) => return Err(EyeUnresolved::Pending(what)),
        CameraBone::Resolved { full_bits } => full_bits,
    };
    let owner_world = inputs
        .owner_world_bits
        .ok_or(EyeUnresolved::Pending("owner_world_matrix_803012d0"))?;
    let bone_world = multiply(&owner_world, &full);
    let eye = row3(&bone_world, 3);

    let euler = (inputs.euler_order4)(owner.rotation)
        .map_err(|error| EyeUnresolved::Provider(error.to_string()))?;
    let mut euler_bits = euler.map(f32::to_bits);
    // The product's fourth row reads the item position x/y in place of the
    // Euler translation x/y; z/w keep the Euler matrix lanes.
    euler_bits[12] = owner.position[0].to_bits();
    euler_bits[13] = owner.position[1].to_bits();
    let basis = multiply(&euler_bits, &full);

    let forward = row3(&basis, 2);
    let unbobbed = PlayerViewCache {
        eye,
        target: [
            eye[0] - forward[0],
            eye[1] - forward[1],
            eye[2] - forward[2],
        ],
        up: row3(&basis, 1),
    };
    let view = apply_view_bob(unbobbed, row3(&basis, 0), row3(&basis, 1), &inputs.bob);
    let finite = [view.eye, view.target, view.up]
        .iter()
        .flatten()
        .all(|v| v.is_finite());
    if !finite {
        return Err(EyeUnresolved::NonFinite);
    }
    Ok(EyeProduction::Written(EyeWrites {
        view,
        unbobbed,
        bone_world_bits: bone_world,
        basis_bits: basis,
    }))
}

/// Player byte +0x5b0 and the cached eye/target/up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewCacheSlot {
    pub computed: bool,
    pub cache: PlayerViewCache,
}

/// Result of one 0x801048d0 read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CacheRead {
    pub cache: PlayerViewCache,
    /// The producer ran during this read.
    pub produced: Option<EyeProduction>,
}

/// 0x801048d0: run the producer only while +0x5b0 is clear, then set it even
/// when the producer returned without writing, and copy the caches. A
/// pending/unresolved producer leaves the slot untouched and publishes nothing.
pub fn read_view_cache(
    slot: &mut ViewCacheSlot,
    produce: impl FnOnce() -> Result<EyeProduction, EyeUnresolved>,
) -> Result<CacheRead, EyeUnresolved> {
    let mut produced = None;
    if !slot.computed {
        let production = produce()?;
        if let EyeProduction::Written(writes) = production {
            slot.cache = writes.view;
        }
        slot.computed = true;
        produced = Some(production);
    }
    Ok(CacheRead {
        cache: slot.cache,
        produced,
    })
}

#[cfg(test)]
mod tests;
