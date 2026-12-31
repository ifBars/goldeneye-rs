use super::*;
use crate::mission::fixtures::wall_trigger_resource;
use ge_core::movement::contact::{request::CONTACT_CAPACITY, shape::PhysicsShape};

fn context() -> MissionContext {
    let mut context = MissionContext::maps_from_resource(wall_trigger_resource([10., 0., 5.]));
    context.place_props().unwrap();
    context
}

fn line(origin: [f32; 3]) -> LineSnapshot {
    LineSnapshot {
        origin,
        delta: [0., 0., 10.],
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: 0,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    }
}

fn touching(context: &MissionContext, origin: [f32; 3]) -> LivePhysicsContacts {
    let mut query_frame = ge_assets::transform::IDENTITY;
    query_frame[12..15].copy_from_slice(&origin);
    let radius = 0.5;
    let request = ContactRequest {
        record_capacity: 64,
        contact_capacity: CONTACT_CAPACITY,
        query_frame,
        shapes: vec![PhysicsShape::Sphere {
            center: [0.; 4],
            radius,
        }],
        origin: [origin[0], origin[1], origin[2], 0.],
        radius,
        resolver_flags: 0,
        collector_flags: 0,
        actor_pass: false,
    };
    let mut contacts = LivePhysicsContacts::empty();
    for _ in 0..2 {
        context
            .props()
            .add_contacts(context, &request, &mut contacts)
            .unwrap();
    }
    contacts
}

#[test]
fn a_trigger_object_stops_shots_only_where_it_stands() {
    let context = context();
    // The second trigger's object is not a static mesh.
    assert_eq!(context.props().counts(), [1, 1, 1]);
    let hit = |origin| context.props().line(&context, &line(origin)).unwrap();
    assert_eq!(hit([11., 1.2, 0.]), Some(0.5));
    assert_eq!(hit([14., 1.2, 0.]), None);
    assert_eq!(hit([1., 1.2, -5.]), None);
}

#[test]
fn a_trigger_object_touches_a_body_and_keeps_its_triangles_apart() {
    use ge_core::movement::contact::record::TriangleSource;
    let context = context();
    let mut near = touching(&context, [11., 1.2, 4.8]);
    assert!(near.records.len() >= 2);
    let keys: std::collections::BTreeSet<_> = near
        .records
        .iter()
        .map(|record| record.collected_record_key)
        .collect();
    assert_eq!(keys.into_iter().collect::<Vec<_>>(), [1, 2]);
    for record in &near.records {
        let corners = near.triangles.triangle(record).unwrap();
        assert!(corners.world_corners().unwrap().iter().all(|c| c[2] == 5.));
    }
    assert!(touching(&context, [14., 1.2, 4.8]).records.is_empty());
}

#[test]
fn a_trigger_object_is_drawn_at_its_record() {
    let context = context();
    let scenes = context.props().scenes(&context).unwrap();
    assert_eq!(scenes.len(), 1);
    let geometry = &scenes[0].1.geometry;
    assert_eq!(geometry.bounds, [[10., 0., 5.], [12., 3., 5.]]);
    assert_eq!(geometry.batches[0].model[12..15], [10., 0., 5.]);
}
