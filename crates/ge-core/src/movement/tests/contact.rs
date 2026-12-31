//! Synthetic geometry only. Capsule and sphere contacts use the reconstructed
//! source kernels; none of these fixtures are extracted game geometry.
use super::{body, identity, item};
use crate::collision::batch::{BatchDescriptor, TriangleDescriptor};
use crate::collision::collector::CollectedRecord;
use crate::collision::frame::CollisionFrame;
use crate::collision::mesh::{
    self, ContactBuffer, MeshRequest, MeshTriangle, RecordQuery, StaticMeshSource,
};
use crate::collision::world::{BspNode, MapBsp, StoredBounds};
use crate::mission::player::physics::Owner;
use crate::movement::body::{
    CONTACT_GROUND, CONTACT_TOUCH, FLAG_NO_HORIZONTAL_CLAMP, FrameTiming, ItemPose, PathBody,
};
use crate::movement::contact::classify::{classify, column_contains};
use crate::movement::contact::kernel::SourceKernel;
use crate::movement::contact::manager::{self, BodyGate, ManagerCall, ManagerHooks};
use crate::movement::contact::pass::{self, ItemComponent, PassEnvironment};
use crate::movement::contact::record::{
    CALLBACK_DONE, CEILING, ContactRecord, ENABLED, EXCLUDED, FLOOR, INSIDE_COLUMN, RecordTriangle,
    TRIANGLE_DOUBLE_SIDED, TRIANGLE_SPECIAL, TriangleSource,
};
use crate::movement::contact::request::{self, ContactRequest};
use crate::movement::contact::resolve::{
    self, CONTACT_CEILING, KernelResult, PendingKernel, ResolveState, ResolveTriangle, ShapeKernel,
    Visit,
};
use crate::movement::contact::shape::{BODY_SHAPE_OFFSET, PhysicsShape};
use crate::movement::contact::zone::{self, NO_ZONE, WorldMap, ZoneWorlds};
use crate::movement::math::Vec4;
use anyhow::{Result, bail};
use std::collections::BTreeMap;

fn player_shape() -> PhysicsShape {
    let mut owner = Owner::from_constructor();
    owner.bind_item(7).unwrap();
    owner
        .apply_player_initialization(Some(0x4003_1234), || Ok(()))
        .unwrap();
    PhysicsShape::from_physics_owner(&owner, BODY_SHAPE_OFFSET).unwrap()
}

#[test]
fn player_shape_is_capsule_and_extent_follows_kind() {
    let shape = player_shape();
    assert_eq!(
        shape,
        PhysicsShape::Capsule {
            point: [0., 0.5, 0., 0.],
            segment: [0., 0.825 - 0.5, 0., 0.].map(|v: f32| v * 2.),
            radius: 0.5,
        }
    );
    assert_eq!(shape.extent(), 0.5);
    // The constructor default is a sphere at +0x18c (kind word zero).
    let fresh = PhysicsShape::from_physics_owner(&Owner::from_constructor(), BODY_SHAPE_OFFSET);
    assert!(matches!(fresh.unwrap(), PhysicsShape::Sphere { .. }));
    let box_shape = PhysicsShape::Box {
        center: [0.; 4],
        half_extents: [3., f32::NAN, 2.],
    };
    assert_eq!(box_shape.extent(), 2.);
    let tie = PhysicsShape::Box {
        center: [0.; 4],
        half_extents: [f32::NAN; 3],
    };
    assert_eq!(tie.extent(), f32::MAX);
    let two = PhysicsShape::KindTwo {
        center: [0.; 4],
        extents: [4., 1., 1.],
    };
    assert_eq!(two.extent(), 4.);
    let other = PhysicsShape::Other {
        kind: 9,
        center: [0.; 4],
        extents: [1.; 3],
    };
    assert_eq!(other.extent(), 0.);
}

#[test]
fn request_flags_capacities_and_capsule_bounds() {
    let mut pose = item();
    pose.position = [1., 2., 3., 9.];
    let req = request::prepare(0, &pose, identity(), player_shape(), false).unwrap();
    assert_eq!((req.record_capacity, req.contact_capacity), (64, 512));
    assert_eq!(&req.query_frame[12..], &[1., 2., 3., 1.]);
    assert_eq!(req.resolver_flags, 0);
    assert_eq!(req.collector_flags, 0);
    assert!(req.actor_pass);
    assert!((req.origin[1] - 2.825).abs() < 1e-6);
    assert_eq!([req.origin[0], req.origin[2], req.origin[3]], [1., 3., 0.]);
    assert!((req.radius - 0.825).abs() < 1e-6);

    let flagged = request::prepare(0xa300, &pose, identity(), player_shape(), false).unwrap();
    assert_eq!(flagged.resolver_flags, 0x3000);
    assert_eq!(flagged.collector_flags, 2);
    assert!(!flagged.actor_pass);
    let listed = request::prepare(0, &pose, identity(), player_shape(), true).unwrap();
    assert_eq!(listed.collector_flags, 2);

    assert!(request::bounding_sphere(&[player_shape(), player_shape()], &identity()).is_err());
    assert_eq!(
        request::bounding_sphere(&[], &identity()).unwrap(),
        ([0.; 4], 0.)
    );
    let tiny = PhysicsShape::Box {
        center: [0.; 4],
        half_extents: [1e-4, 0., 0.],
    };
    assert_eq!(
        request::bounding_sphere(&[tiny], &identity()).unwrap().1,
        0.
    );
}

#[test]
fn column_test_uses_odd_crossings_in_xz() {
    let tri = [[0., 5., 0., 1.], [4., 5., 0., 1.], [0., 5., 4., 1.]];
    assert!(column_contains([1., -100., 1., 0.], &tri));
    assert!(!column_contains([3., 0., 3., 0.], &tri));
    assert!(!column_contains([-1., 0., 1., 0.], &tri));
    assert!(!column_contains([1., 0., 5., 0.], &tri));
}

/// Triangles addressed by `collected_record_key`, identity record matrix.
struct Triangles(Vec<[[f32; 3]; 3]>);
impl TriangleSource for Triangles {
    fn triangle(&mut self, record: &ContactRecord) -> Result<RecordTriangle> {
        let Some(corners) = self.0.get(record.collected_record_key as usize) else {
            bail!("unknown fixture triangle");
        };
        Ok(RecordTriangle {
            record_matrix: identity(),
            corners: *corners,
        })
    }
}

fn floor_triangle(y: f32) -> [[f32; 3]; 3] {
    [[-50., y, -50.], [-50., y, 150.], [150., y, -50.]]
}
/// Wall in the plane x = `x`, facing -X.
fn wall_triangle(x: f32) -> [[f32; 3]; 3] {
    [[x, -100., -100.], [x, 0., 100.], [x, 100., -100.]]
}

fn record(normal: Vec4, a: Vec4, b: Vec4, depth: f32, key: u32) -> ContactRecord {
    ContactRecord {
        normal,
        witness_a: a,
        witness_b: b,
        position_indices: [0, 1, 2],
        collected_record_key: key,
        depth,
        first_corner_key: 0,
        triangle_flags_raw: 0,
        material_raw: 0,
        shape_index: 0,
        byte_4d: 0,
        flags: 0,
    }
}

#[test]
fn classifier_sorts_floors_walls_ceilings_and_back_faces() {
    let mut triangles = Triangles(vec![floor_triangle(0.)]);
    let up = [0., 1., 0., 0.];
    let mut records = vec![
        // Floor: separation points into the surface.
        record(up, [1., 0.1, 1., 0.], [1., -0.1, 1., 0.], 0.2, 0),
        // Wall facing -X.
        record([-1., 0., 0., 0.], [0.; 4], [1., 0., 0., 0.], 0.1, 0),
        // Ceiling.
        record([0., -1., 0., 0.], [0.; 4], [0., 1., 0., 0.], 0.1, 0),
        // Back face: separation agrees with the normal.
        record(up, [0.; 4], [0., 1., 0., 0.], 0.1, 0),
        // Same, but double sided: the normal flips to a ceiling.
        record(up, [0.; 4], [0., 1., 0., 0.], 0.1, 0),
    ];
    records[4].triangle_flags_raw = TRIANGLE_DOUBLE_SIDED;
    records[0].flags = 0xff;
    classify(&mut records, false, &mut triangles).unwrap();
    assert_eq!(records[0].flags, ENABLED | FLOOR | INSIDE_COLUMN);
    assert_eq!(records[1].flags, ENABLED);
    assert_eq!(records[2].flags, ENABLED | CEILING);
    assert_eq!(records[3].flags, 0);
    assert_eq!(records[4].flags, ENABLED | CEILING);
    // The +0x4d byte flips the stored normal first.
    let mut flipped = vec![record(up, [0.; 4], [0., 1., 0., 0.], 0.1, 0)];
    flipped[0].byte_4d = 1;
    classify(&mut flipped, false, &mut triangles).unwrap();
    assert_eq!(flipped[0].flags, ENABLED | CEILING);
}

/// Fixture environment: collects one record per penetrated triangle with the
/// reconstructed kernel and records the provider call order.
struct World {
    triangles: Vec<([[f32; 3]; 3], Vec4)>,
    calls: Vec<&'static str>,
    component: ItemComponent,
    special: bool,
}
impl PassEnvironment for World {
    fn rotation_frame(&mut self, _: u8, _: Vec4) -> Result<[f32; 16]> {
        self.calls.push("frame");
        Ok(identity())
    }
    fn item_listed(&mut self) -> Result<bool> {
        self.calls.push("listed");
        Ok(false)
    }
    fn collect(&mut self, request: &ContactRequest) -> Result<Vec<ContactRecord>> {
        self.calls.push("collect");
        let shape = request.shapes[0].to_request_frame(&request.query_frame)?;
        let mut out = Vec::new();
        for (key, (corners, normal)) in self.triangles.iter().enumerate() {
            let c = corners.map(|p| [p[0], p[1], p[2], 1.]);
            let sub = |a: Vec4, b: Vec4| -> Vec4 { std::array::from_fn(|i| a[i] - b[i]) };
            let tri = ResolveTriangle {
                origin: c[0],
                edges: [sub(c[1], c[0]), sub(c[2], c[0])],
            };
            if let KernelResult::Contact {
                depth,
                witness_a,
                witness_b,
            } = SourceKernel.evaluate(&shape, &tri)?
                && depth > 0.
            {
                let mut r = record(*normal, witness_a, witness_b, depth, key as u32);
                if self.special {
                    r.triangle_flags_raw = TRIANGLE_SPECIAL;
                }
                out.push(r);
            }
        }
        Ok(out)
    }
    fn item_component(&mut self) -> Result<ItemComponent> {
        self.calls.push("component");
        Ok(self.component)
    }
    fn contact_callback(&mut self, _: &ContactRecord) -> Result<()> {
        self.calls.push("callback");
        Ok(())
    }
}

fn world(triangles: Vec<([[f32; 3]; 3], Vec4)>) -> World {
    World {
        triangles,
        calls: Vec::new(),
        component: ItemComponent::Absent,
        special: false,
    }
}

fn player_body() -> PathBody {
    let mut b = body();
    b.flags = FLAG_NO_HORIZONTAL_CLAMP;
    b.tracks_contact_depth = 1;
    b
}

fn run_pass(b: &mut PathBody, pose: &mut ItemPose, w: &mut World) -> Result<pass::PassOutcome> {
    let mut tris = Triangles(w.triangles.iter().map(|t| t.0).collect());
    pass::run(b, pose, 0, player_shape(), w, &mut tris)
}

#[derive(Clone)]
struct StaticMeshFixture {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<MeshTriangle>,
}

impl StaticMeshSource for StaticMeshFixture {
    fn triangle(&self, index: usize) -> Result<MeshTriangle> {
        self.triangles
            .get(index)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("unknown static fixture triangle"))
    }

    fn coordinate(&self, position: u16, axis: usize) -> Result<f32> {
        self.vertices
            .get(usize::from(position))
            .and_then(|position| position.get(axis))
            .copied()
            .ok_or_else(|| anyhow::anyhow!("unknown static fixture coordinate"))
    }
}

struct StaticWorldEnvironment {
    mesh: StaticMeshFixture,
    batch: BatchDescriptor,
    record: CollectedRecord,
    frame: CollisionFrame,
    calls: Vec<&'static str>,
}

impl PassEnvironment for StaticWorldEnvironment {
    fn rotation_frame(&mut self, _: u8, _: Vec4) -> Result<[f32; 16]> {
        self.calls.push("frame");
        Ok(identity())
    }

    fn item_listed(&mut self) -> Result<bool> {
        self.calls.push("listed");
        Ok(false)
    }

    fn collect(&mut self, request: &ContactRequest) -> Result<Vec<ContactRecord>> {
        self.calls.push("collect");
        let mesh_request = MeshRequest::for_physics_shapes(
            request.origin[..3].try_into().unwrap(),
            request.radius,
            &request.query_frame,
            &request.shapes,
        )?;
        let mut contacts = ContactBuffer::new(request.contact_capacity as usize)?;
        mesh::query_record(
            &self.mesh,
            std::slice::from_ref(&self.batch),
            None,
            RecordQuery {
                record: &self.record,
                cached_frame: &self.frame,
                collected_record_key: 0,
            },
            &mesh_request,
            &mut contacts,
            |_, _| Ok(None),
        )?;
        Ok(contacts
            .contacts()
            .iter()
            .map(ContactRecord::from_bound)
            .collect())
    }

    fn item_component(&mut self) -> Result<ItemComponent> {
        self.calls.push("component");
        Ok(ItemComponent::Absent)
    }

    fn contact_callback(&mut self, _: &ContactRecord) -> Result<()> {
        self.calls.push("callback");
        Ok(())
    }
}

struct StaticWorldTriangles {
    vertices: Vec<[f32; 3]>,
}

impl TriangleSource for StaticWorldTriangles {
    fn triangle(&mut self, record: &ContactRecord) -> Result<RecordTriangle> {
        let mut corners = [[0.; 3]; 3];
        for (corner, index) in corners.iter_mut().zip(record.position_indices) {
            *corner = *self
                .vertices
                .get(index as usize)
                .ok_or_else(|| anyhow::anyhow!("unknown current static triangle coordinate"))?;
        }
        Ok(RecordTriangle {
            record_matrix: identity(),
            corners,
        })
    }
}

fn initialized_static_world() -> (StaticWorldEnvironment, StaticWorldTriangles) {
    let vertices = [floor_triangle(0.), wall_triangle(2.)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let triangles = (0..2)
        .map(|triangle| MeshTriangle {
            descriptor: TriangleDescriptor {
                flags_raw: 0,
                position_indices: [
                    (triangle * 3) as u16,
                    (triangle * 3 + 1) as u16,
                    (triangle * 3 + 2) as u16,
                ],
                strip_in_batch: triangle,
                triangle_in_strip: 0,
            },
            first_corner_key: (triangle * 3) as u32,
        })
        .collect();
    let mesh = StaticMeshFixture {
        vertices: vertices.clone(),
        triangles,
    };
    let record = CollectedRecord {
        matrix: identity(),
        geometry_key: 1,
        optional_context_key: 0,
        owner_key: 0,
        slot: 0,
        flags_raw: 0,
    };
    let frame = CollisionFrame::from_record(&record.matrix, record.flags_raw).unwrap();
    (
        StaticWorldEnvironment {
            mesh,
            batch: BatchDescriptor {
                flags_raw: 0,
                material_raw: 7,
                declared_triangles: 2,
                first_triangle: 0,
                triangle_count: 2,
            },
            record,
            frame,
            calls: Vec::new(),
        },
        StaticWorldTriangles { vertices },
    )
}

#[test]
fn pass_pushes_capsule_up_onto_floor_and_grounds_it() {
    let mut w = world(vec![(floor_triangle(0.), [0., 1., 0., 0.])]);
    let mut b = player_body();
    b.contact = CONTACT_TOUCH;
    b.contact_depth = 5.;
    let mut pose = item();
    pose.position = [1., -0.1, 1., 0.];
    let out = run_pass(&mut b, &mut pose, &mut w).unwrap();
    assert_eq!(
        w.calls,
        ["frame", "listed", "collect", "component", "callback"]
    );
    assert_eq!(out.records.len(), 1);
    assert_eq!(
        out.records[0].flags & !CALLBACK_DONE,
        ENABLED | FLOOR | INSIDE_COLUMN
    );
    let visits = out.resolve.unwrap().visits;
    assert_eq!(
        visits,
        [(0, 0, Visit::Applied), (1, 0, Visit::NonPositiveDepth)]
    );
    assert!(pose.position[1].abs() < 1e-6, "{:?}", pose.position);
    assert_eq!(b.contact, CONTACT_GROUND);
    assert_eq!(b.push_out[3], 0.);
    // Depth metric: deepest record (refreshed to ~0) minus |push|, clamped.
    assert_eq!(b.contact_depth, 0.);
}

#[test]
fn wall_blocks_horizontal_motion_and_sets_touch() {
    let mut w = world(vec![(wall_triangle(2.), [-1., 0., 0., 0.])]);
    let mut b = player_body();
    let mut pose = item();
    pose.position = [1.7, 0.5, 0., 0.];
    run_pass(&mut b, &mut pose, &mut w).unwrap();
    assert!((pose.position[0] - 1.5).abs() < 1e-6, "{:?}", pose.position);
    assert_eq!(pose.position[1], 0.5);
    assert_eq!(b.contact, CONTACT_TOUCH);
}

#[test]
fn gravity_step_and_contact_pass_keep_player_standing() {
    let mut w = world(vec![
        (floor_triangle(0.), [0., 1., 0., 0.]),
        (wall_triangle(2.), [-1., 0., 0., 0.]),
    ]);
    let mut b = player_body();
    let mut pose = item();
    pose.position = [1., 0.3, 0., 0.];
    let timing = FrameTiming::initial_image();
    for frame in 0..120 {
        // Walk toward the wall at 3 units per second.
        b.displacement = [3. * timing.product(), 0., 0., 0.];
        b.step(&mut pose, timing, || bail!("player skips the clamp"))
            .unwrap();
        run_pass(&mut b, &mut pose, &mut w).unwrap();
        assert!(
            pose.position[1] > -1e-3,
            "frame {frame}: {:?}",
            pose.position
        );
        assert!(
            pose.position[0] <= 1.5 + 1e-5,
            "frame {frame}: {:?}",
            pose.position
        );
    }
    assert!(pose.position[1].abs() < 1e-3);
    assert!((pose.position[0] - 1.5).abs() < 1e-4);
    assert_eq!(b.contact, CONTACT_GROUND | CONTACT_TOUCH);
    assert!(b.vertical_speed <= 0.);
}

#[test]
fn initialized_static_world_gather_stops_a_falling_capsule_at_floor_and_wall() -> Result<()> {
    let (mut world, mut triangles) = initialized_static_world();
    let mut body = player_body();
    let mut pose = item();
    pose.position = [0.75, 0.3, 0., 0.];
    let timing = FrameTiming::initial_image();

    for frame in 0..120 {
        body.displacement = [3. * timing.product(), 0., 0., 0.];
        body.step(&mut pose, timing, || bail!("player skips the clamp"))?;
        pass::run(
            &mut body,
            &mut pose,
            0,
            player_shape(),
            &mut world,
            &mut triangles,
        )?;
        assert!(
            pose.position[1] >= -1e-3,
            "frame {frame}: capsule crossed floor: {:?}",
            pose.position
        );
        assert!(
            pose.position[0] <= 1.5 + 1e-5,
            "frame {frame}: capsule crossed wall: {:?}",
            pose.position
        );
    }

    assert!(pose.position[1].abs() < 1e-3, "{pose:?}");
    assert!((pose.position[0] - 1.5).abs() < 1e-4, "{pose:?}");
    assert_eq!(body.contact, CONTACT_GROUND | CONTACT_TOUCH);
    assert!(world.calls.contains(&"collect"));
    assert!(world.calls.contains(&"callback"));
    Ok(())
}

#[test]
fn special_triangles_are_excluded_unless_component_matches() {
    let mut w = world(vec![(floor_triangle(0.), [0., 1., 0., 0.])]);
    w.special = true;
    let mut b = player_body();
    let mut pose = item();
    pose.position = [1., -0.1, 1., 0.];
    let out = run_pass(&mut b, &mut pose, &mut w).unwrap();
    // Disabled and excluded: no push, no contact bits, depth list excludes it.
    assert_eq!(out.records[0].flags & (ENABLED | EXCLUDED), EXCLUDED);
    assert_eq!(pose.position[1], -0.1);
    assert_eq!(b.contact, 0);

    let mut w = world(vec![(floor_triangle(0.), [0., 1., 0., 0.])]);
    w.special = true;
    w.component = ItemComponent::MatchesClass;
    let mut b = player_body();
    let mut pose = item();
    pose.position = [1., -0.1, 1., 0.];
    run_pass(&mut b, &mut pose, &mut w).unwrap();
    assert!(pose.position[1].abs() < 1e-6);
}

#[test]
fn empty_collection_skips_resolver_and_depth_block() {
    let mut w = world(vec![]);
    let mut b = player_body();
    b.contact = CONTACT_GROUND;
    b.contact_depth = 0.75;
    let mut pose = item();
    let out = run_pass(&mut b, &mut pose, &mut w).unwrap();
    assert!(out.resolve.is_none());
    assert_eq!(b.contact, 0);
    assert_eq!(b.contact_depth, 0.75);
    assert_eq!(w.calls, ["frame", "listed", "collect", "component"]);
}

#[test]
fn pending_kernel_fails_without_writes() {
    let mut w = world(vec![(floor_triangle(0.), [0., 1., 0., 0.])]);
    let mut b = player_body();
    b.contact = CONTACT_TOUCH;
    let before = b.clone();
    let mut pose = item();
    pose.position = [1., -0.1, 1., 0.];
    let start = pose.clone();
    let mut tris = Triangles(vec![floor_triangle(0.)]);
    let err = pass::run_with_kernel(
        &mut b,
        &mut pose,
        0,
        player_shape(),
        &mut w,
        &mut tris,
        &mut PendingKernel,
    )
    .unwrap_err();
    assert!(err.to_string().contains("kind 1"));
    assert_eq!(b, before);
    assert_eq!(pose, start);
}

fn box_request(flags: u32) -> ContactRequest {
    let mut req = request::prepare(
        0,
        &item(),
        identity(),
        PhysicsShape::Box {
            center: [0.; 4],
            half_extents: [1.; 3],
        },
        false,
    )
    .unwrap();
    req.resolver_flags = flags;
    req
}

#[test]
fn box_contacts_keep_their_depth_and_push_every_iteration() {
    // Kind three returns from the re-evaluation without writes, so the same
    // gathered depth applies in both iterations.
    let req = box_request(0);
    let mut records = vec![record(
        [0., 1., 0., 0.],
        [1., 0.1, 1., 0.],
        [1., -0.1, 1., 0.],
        0.2,
        0,
    )];
    records[0].flags = ENABLED | FLOOR | INSIDE_COLUMN;
    let mut state = ResolveState {
        push_out: [0.; 4],
        contact: 0,
    };
    let mut calls = 0;
    let mut hook = |_: &ContactRecord| -> Result<()> {
        calls += 1;
        Ok(())
    };
    resolve::resolve(
        &req,
        &mut records,
        &mut state,
        2,
        &mut Triangles(vec![floor_triangle(0.)]),
        &mut PendingKernel,
        Some(&mut hook),
    )
    .unwrap();
    assert_eq!(calls, 1);
    assert!((state.push_out[1] - 0.4).abs() < 1e-6);
    assert_eq!(state.contact, CONTACT_GROUND);
}

#[test]
fn resolver_flags_ceilings_exclusion_and_grounded_walls() {
    let tris = || Triangles(vec![floor_triangle(0.)]);
    let wall = |flags| {
        let mut r = record([-1., 0., 0., 0.], [0.; 4], [1., -1., 0., 0.], 0.5, 0);
        r.flags = flags;
        r
    };
    // Both skip flags: immediate return.
    let mut records = vec![wall(ENABLED)];
    let mut state = ResolveState {
        push_out: [0.; 4],
        contact: 0,
    };
    let out = resolve::resolve(
        &box_request(0x3000),
        &mut records,
        &mut state,
        2,
        &mut tris(),
        &mut PendingKernel,
        None,
    )
    .unwrap();
    assert!(out.visits.is_empty());

    // A misaligned wall is skipped on the first iteration and applied with the
    // separation direction on the second.
    let mut records = vec![wall(ENABLED)];
    let mut state = ResolveState {
        push_out: [0.; 4],
        contact: 0,
    };
    let out = resolve::resolve(
        &box_request(0),
        &mut records,
        &mut state,
        2,
        &mut tris(),
        &mut PendingKernel,
        None,
    )
    .unwrap();
    assert_eq!(out.visits[0], (0, 0, Visit::Misaligned));
    assert_eq!(out.visits[1], (1, 0, Visit::Applied));
    assert_eq!(state.contact, CONTACT_TOUCH);
    let s = 0.5 / 2f32.sqrt();
    assert!((state.push_out[0] + s).abs() < 1e-6 && (state.push_out[1] - s).abs() < 1e-6);

    // Grounded before the record: upward wall correction is removed.
    let mut rising = wall(ENABLED);
    rising.witness_b = [1., 1., 0., 0.];
    let mut records = vec![rising];
    let mut state = ResolveState {
        push_out: [0.; 4],
        contact: CONTACT_GROUND,
    };
    resolve::resolve(
        &box_request(0),
        &mut records,
        &mut state,
        2,
        &mut tris(),
        &mut PendingKernel,
        None,
    )
    .unwrap();
    assert_eq!(state.push_out[1], 0.);
    assert!((state.push_out[0] + s).abs() < 1e-6);

    // Ceiling bit and exclusion restoring the word; skip-walls ignores walls.
    let mut ceiling = record([0., -1., 0., 0.], [0.; 4], [0., 1., 0., 0.], 0.5, 0);
    ceiling.flags = ENABLED | CEILING;
    let mut excluded = wall(ENABLED | EXCLUDED);
    excluded.witness_b = [1., 0., 0., 0.];
    let mut records = vec![ceiling, excluded];
    let mut state = ResolveState {
        push_out: [0.; 4],
        contact: 0,
    };
    resolve::resolve(
        &box_request(0),
        &mut records,
        &mut state,
        1,
        &mut tris(),
        &mut PendingKernel,
        None,
    )
    .unwrap();
    assert_eq!(state.contact, CONTACT_CEILING);
    assert_eq!(state.push_out, [0., -0.5, 0., 0.]);
    let mut records = vec![wall(ENABLED)];
    let out = resolve::resolve(
        &box_request(0x1000),
        &mut records,
        &mut ResolveState {
            push_out: [0.; 4],
            contact: 0,
        },
        1,
        &mut tris(),
        &mut PendingKernel,
        None,
    )
    .unwrap();
    assert_eq!(out.visits, [(0, 0, Visit::Ineligible)]);
}

struct Worlds {
    bounds: Vec<StoredBounds>,
    maps: Vec<Option<(u32, Option<MapBsp>)>>,
}
impl ZoneWorlds for Worlds {
    fn count(&self) -> usize {
        self.bounds.len()
    }
    fn bounds(&mut self, index: usize) -> Result<StoredBounds> {
        Ok(self.bounds[index])
    }
    fn map(&mut self, index: usize) -> Result<WorldMap<'_>> {
        Ok(match &self.maps[index] {
            None => WorldMap::NoWorld,
            Some((tag, bsp)) => WorldMap::Map {
                world_tag: *tag,
                bsp: bsp.as_ref(),
            },
        })
    }
}

fn split_bsp() -> MapBsp {
    // Plane x = 0: negative side is zone 3, non-negative side zone 0x102.
    let mut nodes = BTreeMap::new();
    nodes.insert(
        0,
        BspNode {
            plane: [1., 0., 0., 0.],
            children: [-0x102, -3],
        },
    );
    MapBsp {
        nodes,
        zone_count: 0x200,
    }
}

#[test]
fn zone_word_packs_world_tag_and_zone_low_bytes() {
    let everywhere = StoredBounds {
        minimum: [-10.; 3],
        maximum: [10.; 3],
    };
    let mut worlds = Worlds {
        bounds: vec![everywhere],
        maps: vec![Some((0x1234, Some(split_bsp())))],
    };
    let word = zone::zone_word(&mut worlds, [-1., 0., 0.], 16).unwrap();
    assert_eq!(word, 0x3403_0000);
    assert_eq!(zone::item_zone_half(word), 0x3403);
    let word = zone::zone_word(&mut worlds, [1., 0., 0.], 16).unwrap();
    assert_eq!(word, 0x3402_0000);

    worlds.maps[0] = None;
    assert_eq!(
        zone::zone_word(&mut worlds, [1., 0., 0.], 16).unwrap(),
        NO_ZONE
    );
    worlds.maps[0] = Some((1, None));
    assert!(zone::zone_word(&mut worlds, [1., 0., 0.], 16).is_err());
    let mut empty = Worlds {
        bounds: vec![],
        maps: vec![],
    };
    assert_eq!(zone::zone_word(&mut empty, [0.; 3], 16).unwrap(), NO_ZONE);
}

#[derive(Default)]
struct Manager {
    gates: Vec<BodyGate>,
    calls: Vec<ManagerCall>,
}
impl ManagerHooks for Manager {
    fn body_count(&mut self) -> Result<usize> {
        Ok(self.gates.len())
    }
    fn gate(&mut self, body: usize) -> Result<BodyGate> {
        Ok(self.gates[body])
    }
    fn clear_event(&mut self, body: usize) -> Result<()> {
        self.gates[body].event_pending = 0;
        Ok(())
    }
    fn call(&mut self, call: ManagerCall) -> Result<()> {
        // A contact pass raises the event byte, as a body virtual may.
        if let ManagerCall::ContactPass { body, .. } = call {
            self.gates[body].event_pending = 1;
        }
        self.calls.push(call);
        Ok(())
    }
}

#[test]
fn manager_substeps_and_pass_order() {
    let (count, step) = manager::substeps(1. / 30., 1. / 60.).unwrap();
    assert_eq!(count, 2);
    assert_eq!(step, 1. / 30. * 0.5);
    assert_eq!(manager::substeps(f32::NAN, 1.).unwrap().0, 1);
    assert!(manager::substeps(1., 0.).is_err());

    let gate = |registered, flags, post_pass| BodyGate {
        registered,
        flags,
        post_pass,
        event_pending: 1,
    };
    let mut m = Manager {
        gates: vec![
            gate(1, 0, 1),
            gate(1, 0x8, 0),
            gate(0, 0, 1),
            gate(1, 0x20, 1),
        ],
        ..Default::default()
    };
    manager::step(0.01, 1., 0, &mut m).unwrap();
    use ManagerCall::*;
    assert_eq!(
        m.calls,
        [
            PreStep {
                body: 0,
                step: 0.01
            },
            PreStep {
                body: 1,
                step: 0.01
            },
            Prepare { body: 0 },
            Prepare { body: 1 },
            ContactPass {
                body: 0,
                step: 0.01
            },
            Service8032de50,
            Integrate { step: 0.01 },
            PostPass { body: 0 },
            Event { body: 0 },
            Final { body: 0 },
            Final { body: 1 },
        ]
    );
    let mut solver = Manager {
        gates: vec![gate(0, 0, 0)],
        ..Default::default()
    };
    manager::step(0.01, 1., manager::MANAGER_SOLVER, &mut solver).unwrap();
    assert_eq!(
        solver.calls,
        [
            Service8032de50,
            SolverHook { body: 0 },
            Solver80363950,
            Solver80364150,
            Integrate { step: 0.01 },
            Solver803645a0 { step: 0.01 },
        ]
    );
}

#[test]
fn an_upright_body_is_the_capsule_the_owner_stores() {
    for [height, width] in [[1.65f32, 1.], crate::movement::crouch::CROUCHED_BODY] {
        let mut owner = Owner::from_constructor();
        owner
            .set_height_radius(height.to_bits(), width.to_bits())
            .unwrap();
        let stored = PhysicsShape::from_physics_owner(&owner, BODY_SHAPE_OFFSET).unwrap();
        let (
            PhysicsShape::Capsule {
                point: a,
                segment: b,
                radius: c,
            },
            PhysicsShape::Capsule {
                point: x,
                segment: y,
                radius: z,
            },
        ) = (stored, PhysicsShape::upright(height, width))
        else {
            panic!("{stored:?}");
        };
        assert_eq!((a[1], c), (x[1], z));
        assert!((b[1] - y[1]).abs() < 1e-6);
    }
}
