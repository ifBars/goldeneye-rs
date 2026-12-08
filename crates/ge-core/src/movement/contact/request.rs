//! Contact request preparation for the physics contact pass (800f12d0 prefix,
//! request initializer 802ceab0 and bounding sphere 802cda90).
use super::shape::PhysicsShape;
use crate::movement::body::ItemPose;
use crate::movement::math::{self, Vec4};
use anyhow::{Result, bail, ensure};

/// 802ceab0 initial record (+0x8) and contact (+0x78) capacities. The buffers
/// themselves are engine globals; only their sizes are request state.
pub const RECORD_CAPACITY: u32 = 0x40;
pub const CONTACT_CAPACITY: u32 = 0x200;

/// Request +0x144 resolver flags.
pub const RESOLVE_SKIP_WALLS: u32 = 0x1000;
pub const RESOLVE_SKIP_FLOORS: u32 = 0x2000;
/// Request +0xfc collector flag: expand the initial zone's portals.
pub const COLLECT_EXPAND_PORTALS: u32 = 0x2;

/// Physics flag word +0x8 bits read by the gather.
pub const BODY_SKIP_FLOORS: u16 = 0x100;
pub const BODY_SKIP_WALLS: u16 = 0x200;
pub const BODY_NO_ACTOR_PASS: u16 = 0x2000;
pub const BODY_EXPAND_PORTALS: u16 = 0x8000;

const LENGTH_EPSILON: f32 = f32::from_bits(0x3400_0000); // FLT_EPSILON

#[derive(Debug, Clone, PartialEq)]
pub struct ContactRequest {
    pub record_capacity: u32,
    pub contact_capacity: u32,
    /// +0x100: query frame (column-major). Columns 0..2 come from the item's
    /// Euler builder; column 3 is the item position with W forced to one.
    pub query_frame: [f32; 16],
    /// +0x20/+0x24: the body's shapes, in query-frame coordinates.
    pub shapes: Vec<PhysicsShape>,
    /// +0xc..+0x18 (W zero) and +0x1c.
    pub origin: Vec4,
    pub radius: f32,
    /// +0x144
    pub resolver_flags: u32,
    /// +0xfc
    pub collector_flags: u32,
    /// Whether 8027f410 (the actor pass, excluding the body's own item) runs.
    pub actor_pass: bool,
}

/// Builds the request exactly as 800f12d0 does before collection.
/// `rotation_frame` is the output of the item's Euler builder (802a54d0 with
/// the order byte at item+0x93); its column 3 is overwritten here.
/// `item_listed` is the result of the scan of engine list 805d62f0 for an entry
/// whose object +0x3c is this item (identity unresolved; the caller supplies it).
pub fn prepare(
    body_flags: u16,
    item: &ItemPose,
    rotation_frame: [f32; 16],
    shape: PhysicsShape,
    item_listed: bool,
) -> Result<ContactRequest> {
    let mut query_frame = rotation_frame;
    query_frame[12..16].copy_from_slice(&item.position);
    query_frame[15] = 1.;
    ensure!(
        query_frame.iter().all(|v| v.is_finite()),
        "nonfinite contact query frame"
    );
    let shapes = vec![shape];
    let (origin, radius) = bounding_sphere(&shapes, &query_frame)?;
    let mut resolver_flags = 0;
    if body_flags & BODY_SKIP_FLOORS != 0 {
        resolver_flags |= RESOLVE_SKIP_FLOORS;
    }
    if body_flags & BODY_SKIP_WALLS != 0 {
        resolver_flags |= RESOLVE_SKIP_WALLS;
    }
    let mut collector_flags = 0;
    if item_listed || body_flags & BODY_EXPAND_PORTALS != 0 {
        collector_flags |= COLLECT_EXPAND_PORTALS;
    }
    Ok(ContactRequest {
        record_capacity: RECORD_CAPACITY,
        contact_capacity: CONTACT_CAPACITY,
        query_frame,
        shapes,
        origin,
        radius,
        resolver_flags,
        collector_flags,
        actor_pass: body_flags & BODY_NO_ACTOR_PASS == 0,
    })
}

/// Source 802cda90 for zero or one shape. Several shapes use the iterative
/// 802ce180 path, which is not reconstructed and is reported as an error.
pub fn bounding_sphere(shapes: &[PhysicsShape], frame: &[f32; 16]) -> Result<(Vec4, f32)> {
    let shape = match shapes {
        [] => return Ok(([0.; 4], 0.)),
        [shape] => shape,
        _ => bail!("multi-shape bounding sphere 802ce180 is not reconstructed"),
    };
    let (center, radius) = match *shape {
        PhysicsShape::Sphere { center, radius } => (center, radius),
        PhysicsShape::Capsule {
            point,
            segment,
            radius,
        } => {
            // Paired x²+y² sum, then z² fused into it; exact-zero guard.
            let xy = segment[0] * segment[0] + segment[1] * segment[1];
            let squared = segment[2].mul_add(segment[2], xy);
            let length = if squared == 0. {
                0.
            } else {
                math::newton_length(squared)
            };
            let center = math::add(point, math::scale(segment, 0.5));
            (center, radius + 0.5 * length)
        }
        PhysicsShape::KindTwo { center, extents }
        | PhysicsShape::Box {
            center,
            half_extents: extents,
        }
        | PhysicsShape::Other {
            center, extents, ..
        } => {
            let squared =
                (extents[0] * extents[0] + extents[1] * extents[1]) + extents[2] * extents[2];
            let length = if squared > LENGTH_EPSILON {
                math::newton_length(squared)
            } else {
                0.
            };
            (center, length)
        }
    };
    let mut origin = math::transform(frame, [center[0], center[1], center[2], 1.]);
    origin[3] = 0.;
    ensure!(
        origin.iter().all(|v| v.is_finite()) && radius.is_finite(),
        "nonfinite contact bounding sphere"
    );
    Ok((origin, radius))
}
