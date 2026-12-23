//! Source 800f12d0 (`XItemPhysics_Path` vtable +0x60): request preparation,
//! collection, classification, the item-class filter, the two-iteration
//! resolver and the existing epilogue, in source order.
use super::classify::classify;
use super::kernel::SourceKernel;
use super::record::{ContactRecord, ENABLED, EXCLUDED, TRIANGLE_SPECIAL, TriangleSource};
use super::request::{self, ContactRequest};
use super::resolve::{self, CONTACT_PASS_ITERATIONS, ResolveOutcome, ResolveState, ShapeKernel};
use super::shape::PhysicsShape;
use crate::movement::body::{ItemPose, PathBody};
use crate::movement::math::{Vec4, ZERO};
use anyhow::{Result, ensure};

/// The item's component at item+0x154 checked against class 80539ce0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemComponent {
    Absent,
    MatchesClass,
    OtherClass,
}

/// Engine owners the pass reaches. Each is an explicit provider; none may
/// report success for work it did not perform.
pub trait PassEnvironment {
    /// 802a54d0 with the item's order byte (+0x93) and rotation (+0xd8).
    fn rotation_frame(&mut self, order: u8, angles: Vec4) -> Result<[f32; 16]>;
    /// Scan of engine list 805d62f0 for an entry whose object +0x3c is this
    /// item (forces portal expansion).
    fn item_listed(&mut self) -> Result<bool>;
    /// 8027e400 (world), then 8027f410 when `request.actor_pass`, then the
    /// record consumer 802ceb00. Returns contact records in buffer order.
    fn collect(&mut self, request: &ContactRequest) -> Result<Vec<ContactRecord>>;
    fn item_component(&mut self) -> Result<ItemComponent>;
    /// 800f0e00 for a record, once, before its push is applied.
    fn contact_callback(&mut self, record: &ContactRecord) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct PassOutcome {
    pub request: ContactRequest,
    pub records: Vec<ContactRecord>,
    /// None when no contact was gathered (the resolver and depth block are skipped).
    pub resolve: Option<ResolveOutcome>,
}

/// Runs the contact pass. On error the body and item are left unchanged.
pub fn run(
    body: &mut PathBody,
    item: &mut ItemPose,
    euler_order: u8,
    shape: PhysicsShape,
    env: &mut impl PassEnvironment,
    triangles: &mut impl TriangleSource,
) -> Result<PassOutcome> {
    run_with_kernel(
        body,
        item,
        euler_order,
        shape,
        env,
        triangles,
        &mut SourceKernel,
    )
}

/// Same source pass with an injectable kernel provider for focused tests and
/// unreconstructed shape kinds. Normal callers use [`run`].
pub fn run_with_kernel(
    body: &mut PathBody,
    item: &mut ItemPose,
    euler_order: u8,
    shape: PhysicsShape,
    env: &mut impl PassEnvironment,
    triangles: &mut impl TriangleSource,
    kernel: &mut impl ShapeKernel,
) -> Result<PassOutcome> {
    let mut next = body.clone();
    let mut pose = item.clone();
    next.begin_contact_pass();
    let frame = env.rotation_frame(euler_order, pose.rotation)?;
    let listed = env.item_listed()?;
    let request = request::prepare(next.flags, &pose, frame, shape, listed)?;
    let mut records = env.collect(&request)?;
    ensure!(
        records.len() <= request.contact_capacity as usize,
        "collected contacts exceed the request capacity"
    );
    next.push_out = ZERO;
    classify(&mut records, false, triangles)?;
    if env.item_component()? != ItemComponent::MatchesClass {
        for record in &mut records {
            if record.triangle_flags_raw & TRIANGLE_SPECIAL != 0 {
                record.flags = (record.flags & !ENABLED) | EXCLUDED;
            }
        }
    }
    let resolve = if records.is_empty() {
        None
    } else {
        let mut hook = |record: &ContactRecord| env.contact_callback(record);
        let mut state = ResolveState {
            push_out: next.push_out,
            contact: next.contact,
        };
        let outcome = resolve::resolve(
            &request,
            &mut records,
            &mut state,
            CONTACT_PASS_ITERATIONS,
            triangles,
            kernel,
            Some(&mut hook),
        )?;
        next.push_out = state.push_out;
        next.contact = state.contact;
        Some(outcome)
    };
    let depths: Vec<(f32, bool)> = records
        .iter()
        .map(|r| (r.depth, r.flags & EXCLUDED != 0))
        .collect();
    next.finish_contact_pass(&mut pose, &depths);
    *body = next;
    *item = pose;
    Ok(PassOutcome {
        request,
        records,
        resolve,
    })
}
