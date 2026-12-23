//! Source 802cf760: iterative push-out over classified contacts, producing the
//! physics contact word bits and the accumulated push-out vector.
use super::record::{
    CALLBACK_DONE, CEILING, ContactRecord, ENABLED, EXCLUDED, FLOOR, INSIDE_COLUMN, NO_VERTICAL,
    TriangleSource, separation_direction,
};
use super::request::{ContactRequest, RESOLVE_SKIP_FLOORS, RESOLVE_SKIP_WALLS};
use super::shape::PhysicsShape;
use crate::movement::body::{CONTACT_GROUND, CONTACT_TOUCH};
use crate::movement::math::{self, Vec4};
use anyhow::{Context, Result, ensure};

/// Contact word bit set by ceiling-class records (+0x4e bit 0x10).
pub const CONTACT_CEILING: u16 = 0x8;
/// The contact pass passes two iterations.
pub const CONTACT_PASS_ITERATIONS: u32 = 2;

const FIRST_PASS_ALIGNMENT: f32 = f32::from_bits(0x3f7f_ff58); // 0.99999
const FLOOR_ALIGNMENT: f32 = f32::from_bits(0x3f7f_f972); // 0.9999

/// Current-frame triangle as the resolver builds it: corner zero plus the two
/// edges from it (all W lanes from W=1 corners).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolveTriangle {
    pub origin: Vec4,
    pub edges: [Vec4; 2],
}

/// Result of a shape/triangle re-evaluation (802cc880 kinds 0..2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KernelResult {
    /// Depth stored, witnesses rewritten (W lanes zero).
    Contact {
        depth: f32,
        witness_a: Vec4,
        witness_b: Vec4,
    },
    /// Negative depth stored; witnesses left as they were.
    Separated { depth: f32 },
}

/// Distance-kernel dispatch used by 802cc880. The source provider reconstructs
/// kinds zero (802dc330) and one (802d90c0); implementations must not invent a
/// result for unsupported geometry such as kind two (802db040).
pub trait ShapeKernel {
    fn evaluate(
        &mut self,
        shape: &PhysicsShape,
        triangle: &ResolveTriangle,
    ) -> Result<KernelResult>;
}

/// Kernel provider used only when a test or caller intentionally wants every
/// reached shape evaluation to remain pending.
pub struct PendingKernel;
impl ShapeKernel for PendingKernel {
    fn evaluate(&mut self, shape: &PhysicsShape, _: &ResolveTriangle) -> Result<KernelResult> {
        anyhow::bail!(
            "shape/triangle kernel for physics shape kind {} is not reconstructed",
            shape.kind()
        )
    }
}

/// Which records the resolver visits and how (for traces/tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visit {
    Ineligible,
    NonPositiveDepth,
    Misaligned,
    Applied,
    Excluded,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolveOutcome {
    /// (iteration, record index, visit) in source order.
    pub visits: Vec<(u32, usize, Visit)>,
}

/// The body's push-out accumulator (physics +0xec) and contact word (+0xa).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolveState {
    pub push_out: Vec4,
    pub contact: u16,
}

/// Per-record pass hook (800f0e00 for path bodies).
pub type ContactHook<'a> = &'a mut dyn FnMut(&ContactRecord) -> Result<()>;

/// `fcmpo a, b; ble`-style skip: true unless `a > b` (unordered skips).
fn not_greater(a: f32, b: f32) -> bool {
    a.partial_cmp(&b) != Some(std::cmp::Ordering::Greater)
}

/// Runs the resolver. On error no record, push-out or contact word is written.
/// `callback` is the pass's per-record hook (800f0e00 for path bodies), run
/// once per record before its push is applied.
pub fn resolve(
    request: &ContactRequest,
    records: &mut [ContactRecord],
    state: &mut ResolveState,
    iterations: u32,
    triangles: &mut impl TriangleSource,
    kernel: &mut impl ShapeKernel,
    mut callback: Option<ContactHook<'_>>,
) -> Result<ResolveOutcome> {
    let skip_walls = request.resolver_flags & RESOLVE_SKIP_WALLS != 0;
    let skip_floors = request.resolver_flags & RESOLVE_SKIP_FLOORS != 0;
    let mut visits = Vec::new();
    if skip_walls && skip_floors {
        return Ok(ResolveOutcome { visits });
    }
    let mut work = records.to_vec();
    let mut push = state.push_out;
    let mut word = state.contact;
    for iteration in 0..iterations {
        for (index, record) in work.iter_mut().enumerate() {
            let floor = record.flags & FLOOR != 0;
            let eligible = (!skip_walls && !floor) || (!skip_floors && floor);
            if record.flags & ENABLED == 0 || !eligible {
                visits.push((iteration, index, Visit::Ineligible));
                continue;
            }
            let corners = triangles.triangle(record)?.world_corners()?;
            let shape = request
                .shapes
                .get(usize::from(record.shape_index))
                .with_context(|| format!("contact shape index {} is absent", record.shape_index))?;
            reevaluate(request, shape, &corners, push, record, kernel)?;

            let n = separation_direction(record);
            let mut direction = n;
            let mut alignment = 0f32;
            if record.flags & INSIDE_COLUMN == 0 {
                let normal = record.normal;
                alignment = n[2].mul_add(normal[2], n[0] * normal[0])
                    + n[3].mul_add(normal[3], n[1] * normal[1]);
                if iteration < 1 {
                    direction = normal;
                }
                if alignment < 0. {
                    if iteration < 1 {
                        direction = direction.map(|v| -v);
                    }
                    alignment = -alignment;
                }
            }
            let depth = record.depth;
            if not_greater(depth, 0.) {
                visits.push((iteration, index, Visit::NonPositiveDepth));
                continue;
            }
            if iteration == 0 && not_greater(alignment, FIRST_PASS_ALIGNMENT) && !floor {
                visits.push((iteration, index, Visit::Misaligned));
                continue;
            }
            let mut correction = math::scale(direction, depth);
            let before = word;
            if record.flags & NO_VERTICAL != 0 {
                correction[1] = 0.;
            }
            if floor {
                if record.flags & INSIDE_COLUMN == 0 && not_greater(alignment, FLOOR_ALIGNMENT) {
                    visits.push((iteration, index, Visit::Misaligned));
                    continue;
                }
                word |= CONTACT_GROUND;
                correction[0] = 0.;
                correction[2] = 0.;
            } else {
                word |= if record.flags & CEILING != 0 {
                    CONTACT_CEILING
                } else {
                    CONTACT_TOUCH
                };
                if before & CONTACT_GROUND != 0 && correction[1] > 0. {
                    correction[1] = 0.;
                }
            }
            if record.flags & CALLBACK_DONE == 0 {
                if let Some(hook) = callback.as_mut() {
                    hook(record)?;
                }
                record.flags |= CALLBACK_DONE;
            }
            if record.flags & EXCLUDED != 0 {
                word = before;
                visits.push((iteration, index, Visit::Excluded));
            } else {
                push = std::array::from_fn(|lane| push[lane] - correction[lane]);
                ensure!(push.iter().all(|v| v.is_finite()), "push-out overflow");
                visits.push((iteration, index, Visit::Applied));
            }
        }
    }
    records.clone_from_slice(&work);
    state.push_out = push;
    state.contact = word;
    Ok(ResolveOutcome { visits })
}

/// 802cc880 call site: kinds 0..2 are re-evaluated against the current
/// triangle with the shape moved by the push so far; any other kind returns
/// early in the source without touching depth or witnesses.
fn reevaluate(
    request: &ContactRequest,
    shape: &PhysicsShape,
    corners: &[Vec4; 3],
    push: Vec4,
    record: &mut ContactRecord,
    kernel: &mut impl ShapeKernel,
) -> Result<()> {
    if shape.kind() > 2 {
        return Ok(());
    }
    let mut moved = shape.to_request_frame(&request.query_frame)?;
    moved.offset_first_vector(push);
    let sub = |a: Vec4, b: Vec4| -> Vec4 { std::array::from_fn(|i| a[i] - b[i]) };
    let triangle = ResolveTriangle {
        origin: corners[0],
        edges: [sub(corners[1], corners[0]), sub(corners[2], corners[0])],
    };
    match kernel.evaluate(&moved, &triangle)? {
        KernelResult::Contact {
            depth,
            witness_a,
            witness_b,
        } => {
            record.depth = depth;
            record.witness_a = witness_a;
            record.witness_b = witness_b;
        }
        KernelResult::Separated { depth } => record.depth = depth,
    }
    Ok(())
}
