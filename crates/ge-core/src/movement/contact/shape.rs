//! Physics collision shape at physics +0x18c (0x40 bytes, kind word at +0x3c).
//! Only the words a kind reads are loaded, so an unwritten unused word in the
//! sparse owner is never turned into an implied zero.
use crate::mission::player::physics::Owner as PhysicsOwner;
use crate::movement::math::{self, Vec4};
use anyhow::{Context, Result, bail};

/// Physics owner offset of the body's shape (`800f12d0` stores `P+0x18c` as
/// the request's only shape).
pub const BODY_SHAPE_OFFSET: usize = 0x18c;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PhysicsShape {
    /// Kind 0: center +0x0, radius +0x10.
    Sphere { center: Vec4, radius: f32 },
    /// Kind 1: start point +0x0, segment vector +0x10, radius +0x20.
    Capsule {
        point: Vec4,
        segment: Vec4,
        radius: f32,
    },
    /// Kind 2: center +0x0, extents +0x30..+0x38. Its kernel and resolver
    /// transform are not reconstructed.
    KindTwo { center: Vec4, extents: [f32; 3] },
    /// Kind 3: oriented box center +0x0, half extents +0x30..+0x38. Its axes are
    /// not read by any rule reconstructed here.
    Box {
        center: Vec4,
        half_extents: [f32; 3],
    },
    /// Any other kind word; extent and bounding rules still have defined arms.
    Other {
        kind: u32,
        center: Vec4,
        extents: [f32; 3],
    },
}

fn word(owner: &PhysicsOwner, offset: usize) -> Result<f32> {
    Ok(f32::from_bits(owner.word(offset).with_context(|| {
        format!("physics shape +{offset:#x} is unwritten")
    })?))
}
fn vector(owner: &PhysicsOwner, offset: usize) -> Result<Vec4> {
    let mut out = [0.; 4];
    for (lane, value) in out.iter_mut().enumerate() {
        *value = word(owner, offset + 4 * lane)?;
    }
    Ok(out)
}

impl PhysicsShape {
    /// The capsule `800ef760` stores for a body taller than wide, standing on
    /// the item's position.
    pub fn upright(height: f32, width: f32) -> Self {
        let radius = width * 0.5;
        Self::Capsule {
            point: [0., radius, 0., 0.],
            segment: [0., height - width, 0., 0.],
            radius,
        }
    }

    pub fn kind(&self) -> u32 {
        match self {
            Self::Sphere { .. } => 0,
            Self::Capsule { .. } => 1,
            Self::KindTwo { .. } => 2,
            Self::Box { .. } => 3,
            Self::Other { kind, .. } => *kind,
        }
    }

    /// Reads the shape at `base` of the sparse physics owner.
    pub fn from_physics_owner(owner: &PhysicsOwner, base: usize) -> Result<Self> {
        let kind = owner
            .word(base + 0x3c)
            .context("physics shape kind is unwritten")?;
        let extents = |owner: &PhysicsOwner| -> Result<[f32; 3]> {
            Ok([
                word(owner, base + 0x30)?,
                word(owner, base + 0x34)?,
                word(owner, base + 0x38)?,
            ])
        };
        Ok(match kind {
            0 => Self::Sphere {
                center: vector(owner, base)?,
                radius: word(owner, base + 0x10)?,
            },
            1 => Self::Capsule {
                point: vector(owner, base)?,
                segment: vector(owner, base + 0x10)?,
                radius: word(owner, base + 0x20)?,
            },
            2 => Self::KindTwo {
                center: vector(owner, base)?,
                extents: extents(owner)?,
            },
            3 => Self::Box {
                center: vector(owner, base)?,
                half_extents: extents(owner)?,
            },
            kind => Self::Other {
                kind,
                center: vector(owner, base)?,
                extents: extents(owner)?,
            },
        })
    }

    /// Source 802cd5d0. Kind 3 tail-calls 802d1280: the smallest of the three
    /// half extents, starting from f32::MAX and replacing only on a strict
    /// `<` (an unordered lane is never selected). Other kinds return zero.
    pub fn extent(&self) -> f32 {
        match *self {
            Self::Sphere { radius, .. } => radius,
            Self::Capsule { radius, .. } => radius,
            Self::KindTwo { extents, .. } => extents[0],
            Self::Box { half_extents, .. } => {
                let mut smallest = f32::MAX;
                for value in half_extents {
                    if value < smallest {
                        smallest = value;
                    }
                }
                smallest
            }
            Self::Other { .. } => 0.,
        }
    }

    /// Resolver-side transform into the request frame: 802d0820 for spheres
    /// (center W=1, output W=0) and 8033c860 for capsules (point W=1 then W=0;
    /// the segment keeps its own W). Kinds 2 and 3 use 802d0b80/802d12c0,
    /// which are not reconstructed.
    pub fn to_request_frame(&self, frame: &[f32; 16]) -> Result<Self> {
        let point = |p: Vec4| {
            let mut out = math::transform(frame, [p[0], p[1], p[2], 1.]);
            out[3] = 0.;
            out
        };
        Ok(match *self {
            Self::Sphere { center, radius } => Self::Sphere {
                center: point(center),
                radius,
            },
            Self::Capsule {
                point: start,
                segment,
                radius,
            } => Self::Capsule {
                point: point(start),
                segment: math::transform(frame, segment),
                radius,
            },
            _ => bail!(
                "resolver transform for physics shape kind {} is not reconstructed",
                self.kind()
            ),
        })
    }

    /// The resolver adds the accumulated push-out to the shape's first vector
    /// (all four lanes) before re-evaluation.
    pub fn offset_first_vector(&mut self, delta: Vec4) {
        match self {
            Self::Sphere { center, .. }
            | Self::KindTwo { center, .. }
            | Self::Box { center, .. }
            | Self::Other { center, .. } => *center = math::add(*center, delta),
            Self::Capsule { point, .. } => *point = math::add(*point, delta),
        }
    }
}
