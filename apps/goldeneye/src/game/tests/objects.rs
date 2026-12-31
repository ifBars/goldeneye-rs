use super::*;
use ge_assets::frontend_script::read_at;
use ge_core::movement::contact::{request::ContactRequest, shape::PhysicsShape};

use crate::mesh_query::LivePhysicsContacts;

const FILE: u32 = 0x0100_0001;

fn put(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn moved(x: f32) -> [f32; 16] {
    let mut matrix = transform::IDENTITY;
    matrix[12] = x;
    matrix
}

fn trigger(row: u64) -> TriggerId {
    TriggerId::new(row).unwrap()
}

/// A sequence that shows a model in slot 1 from frame 0 to 10, a second one
/// held by it from frame 5 to 20, and starts another sequence. The first moves
/// 2 a frame along X; the second stands 1 above its parent.
fn sequence() -> Vec<u8> {
    let mut data = vec![0; 0x300];
    put(&mut data, 0, 0x300);
    put(&mut data, 0x34, 0x100 - 0x34);
    let commands = [
        // opcode, start, duration, tracks, slot, parent
        (3, 0u16, 10u16, 0u16, 1, 255, 0x8200_0004),
        (3, 5, 15, 1, 2, 1, 0x0200_0005),
        (4, 0, 20, 0, 3, 255, 0x8400_0006),
    ];
    let mut at = 0x44;
    for (opcode, start, duration, tracks, slot, parent, reference) in commands {
        data[at] = opcode;
        data[at + 1] = 24;
        data[at + 4..at + 6].copy_from_slice(&start.to_be_bytes());
        data[at + 6..at + 8].copy_from_slice(&duration.to_be_bytes());
        data[at + 8..at + 10].copy_from_slice(&tracks.to_be_bytes());
        data[at + 10] = slot;
        data[at + 11] = parent;
        put(&mut data, at + 16, OWN_FILE);
        put(&mut data, at + 20, reference);
        at += 24;
    }
    data[at] = 0x12;
    // Two track bundles, each with a translation.
    for (index, bundle, keys) in [(0, 0x120, 0x180), (1, 0x140, 0x1c0)] {
        let field = 0x100 + index * 4;
        put(&mut data, field, (bundle - field) as u32);
        put(&mut data, bundle + 4, TRANSLATION);
        put(&mut data, bundle + 8, TRANSLATION);
        put(&mut data, bundle + 12, 2 << 16);
        put(&mut data, bundle + 16, (keys - (bundle + 16)) as u32);
    }
    let keys = [
        (0x180, [0., 0., 0., 0., 10., 20., 0., 0.]),
        (0x1c0, [0., 0., 1., 0., 20., 0., 1., 0.]),
    ];
    for (at, values) in keys {
        for (index, value) in values.into_iter().enumerate() {
            put(&mut data, at + index * 4, f32::to_bits(value));
        }
    }
    data
}

#[test]
fn a_sequence_shows_each_model_where_it_first_stands() {
    let data = sequence();
    let (models, nested) = shown(read_at(&data, 0).unwrap()).unwrap();
    assert_eq!(nested, 1);
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].frames, Some([0., 10.]));
    assert_eq!(models[0].local, transform::IDENTITY);
    // Its parent has moved 10 by frame 5.
    assert_eq!(models[1].frames, Some([5., 20.]));
    assert_eq!(models[1].local[12..15], [10., 1., 0.]);
    assert_eq!(models[1].reference, 0x0200_0005);
}

#[test]
fn an_object_shows_and_blocks_only_while_its_trigger_has_it() {
    let part = |row, frames| Part {
        trigger: trigger(row),
        file: FILE,
        entity: 0,
        matrix: transform::IDENTITY,
        frames,
        solid: true,
    };
    let solid = |x| {
        Some(Solid {
            file: FILE,
            node: 0x100,
            line_node: None,
            matrix: moved(x),
        })
    };
    let switches: Switches = (0..3).map(|_| AtomicBool::new(false)).collect();
    let objects = Objects {
        parts: vec![
            part(1, None),
            part(2, Some([0., 5.])),
            part(2, Some([5., 9.])),
        ],
        solids: vec![solid(1.), solid(2.), None],
        switches: Some(switches.clone()),
        files: Default::default(),
    };
    let shown = || -> Vec<_> { switches.iter().map(|s| s.load(Ordering::Relaxed)).collect() };
    let now = objects.refresh(|id| (id == trigger(2)).then_some(0.));
    assert_eq!(shown(), [false, true, false]);
    assert_eq!(now.now, [solid(2.).unwrap()]);
    let now = objects.refresh(|id| Some(if id == trigger(2) { 5. } else { 0. }));
    assert_eq!(shown(), [true, false, true]);
    assert_eq!(now.now, [solid(1.).unwrap()]);
    assert!(objects.refresh(|_| None).now.is_empty());
}

#[test]
fn a_body_touches_the_solid_objects_near_it_after_the_level_itself() {
    let edb = Edb::parse(crate::mesh_query::tests::data()).unwrap();
    let at = |x| Solid {
        file: FILE,
        node: 0x100,
        line_node: Some(0x100),
        matrix: moved(x),
    };
    let solids = Solids {
        now: vec![at(0.), at(50.), at(0.)],
        files: Arc::new(HashMap::from([(FILE, edb)])),
    };
    let mut request = ContactRequest {
        record_capacity: 16,
        contact_capacity: 8,
        query_frame: transform::IDENTITY,
        shapes: vec![PhysicsShape::Sphere {
            center: [0.; 4],
            radius: 0.5,
        }],
        origin: [0.; 4],
        radius: 0.5,
        resolver_flags: 0,
        collector_flags: 0,
        actor_pass: false,
    };
    let mut contacts = LivePhysicsContacts::empty();
    solids.collect_from(&[], &request, &mut contacts).unwrap();
    assert_eq!(contacts.records.len(), 2);
    // More contacts keep keys of their own, and stay below the capacity.
    request.contact_capacity = 4;
    solids.collect_from(&[], &request, &mut contacts).unwrap();
    let keys: std::collections::BTreeSet<_> = contacts
        .records
        .iter()
        .map(|record| record.collected_record_key)
        .collect();
    assert_eq!((contacts.records.len(), keys.len()), (3, 3));

    request.query_frame = moved(50.);
    request.origin[0] = 50.;
    let mut contacts = LivePhysicsContacts::empty();
    solids.collect_from(&[], &request, &mut contacts).unwrap();
    assert_eq!(contacts.records.len(), 1);

    // The triangle lies flat at height 0, one unit wide.
    let line = |x: f32| LineSnapshot {
        origin: [x + 0.25, 1., 0.25],
        delta: [0., -4., 0.],
        constructor_delta: None,
        maximum_parameter: 1.,
        filter_slot: FILTER_SLOT,
        filter_flags: 0,
        required_any: 0,
        excluded_any: 0,
        stop_first_raw: 0,
    };
    assert_eq!(
        solids.contact_from(&[], &line(50.)).unwrap().unwrap().0,
        0.25
    );
    assert_eq!(solids.contact_from(&[], &line(60.)).unwrap(), None);

    let lost = Solids {
        files: Default::default(),
        ..solids
    };
    assert!(lost.collect_from(&[], &request, &mut contacts).is_err());
}

#[test]
fn a_solid_model_is_the_one_its_entity_row_names() {
    let mut data = crate::mesh_query::tests::data();
    // Two entities; the geometry directory has one row, and only the second
    // entity is the mesh.
    put(&mut data, 0x50, 0x20000);
    put(&mut data, 0x54, 0x700 - 0x54);
    put(&mut data, 0x700, 0x0200_0001);
    put(&mut data, 0x708, 0x780);
    put(&mut data, 0x714, 0x0200_0002);
    put(&mut data, 0x71c, 0x100);
    let edb = Edb::parse(data).unwrap();
    let part = |entity, solid| Part {
        trigger: trigger(1),
        file: FILE,
        entity,
        matrix: moved(3.),
        frames: None,
        solid,
    };
    let found = solid(&edb, &part(1, true)).unwrap().unwrap();
    // Without a shape of its own for lines, it lets bullets through, as the
    // level's own models do.
    assert_eq!((found.node, found.line_node), (0x100, None));
    assert_eq!(solid(&edb, &part(1, false)).unwrap(), None);
    assert!(solid(&edb, &part(2, true)).is_err());
}
