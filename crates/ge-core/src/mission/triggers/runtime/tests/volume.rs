use super::*;

fn generic_at(radius_squared: f32, position: [f32; 3], header: u32) -> Runtime {
    let mut seed = seed(1, TriggerKind::Generic);
    seed.radius_squared_bits = Some(radius_squared.to_bits());
    seed.position_bits = [
        position[0].to_bits(),
        position[1].to_bits(),
        position[2].to_bits(),
        0xdead_beef,
    ];
    seed.header = header;
    runtime(vec![seed])
}

#[test]
fn distance_sums_horizontal_squares_before_the_fused_vertical_term() {
    let d = distance_squared([3.0, 4.0, 12.0], [0.0; 3]);
    assert_eq!(d, 169.0);
    // The fourth position word is never read.
    let mut rt = generic_at(169.0, [3.0, 4.0, 12.0], header::SKIP_ROOM_GATE);
    let mut host = FakeHost::default();
    let report = rt.tree_pass(&mut host);
    assert!(report.complete());
    assert_eq!(
        state_of(&rt, 1) & state::ACTIVE,
        state::ACTIVE,
        "boundary is inside"
    );
}

#[test]
fn outside_radius_and_nan_distances_never_activate() {
    let mut rt = generic_at(168.9, [3.0, 4.0, 12.0], header::SKIP_ROOM_GATE);
    let mut host = FakeHost::default();
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(state_of(&rt, 1), 0);

    let mut rt = generic_at(f32::MAX, [f32::NAN, 0.0, 0.0], header::SKIP_ROOM_GATE);
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(state_of(&rt, 1), 0);
}

#[test]
fn room_gate_runs_after_the_radius_and_is_skipped_by_header_bit() {
    let mut host = FakeHost {
        room: Some(false),
        ..FakeHost::default()
    };
    let mut rt = generic_at(1.0, [0.0; 3], 0);
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(state_of(&rt, 1), 0);
    assert_eq!(host.rooms_asked, vec![0x0102]);

    let mut rt = generic_at(1.0, [5.0, 0.0, 0.0], 0);
    host.rooms_asked.clear();
    assert!(rt.tree_pass(&mut host).complete());
    assert!(
        host.rooms_asked.is_empty(),
        "radius rejects before the room gate"
    );

    let mut rt = generic_at(1.0, [0.0; 3], header::SKIP_ROOM_GATE);
    assert!(rt.tree_pass(&mut host).complete());
    assert!(host.rooms_asked.is_empty());
    assert_eq!(state_of(&rt, 1), state::ACTIVE);
}

#[test]
fn shape_gate_only_applies_with_a_shape_selector() {
    let mut host = FakeHost {
        shape: Some(false),
        ..FakeHost::default()
    };
    let mut rt = generic_at(1.0, [0.0; 3], header::SKIP_ROOM_GATE);
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(state_of(&rt, 1), state::ACTIVE);

    let mut shaped = seed(1, TriggerKind::Generic);
    shaped.header = header::SKIP_ROOM_GATE;
    shaped.property_mask = property::SHAPE;
    let mut rt = runtime(vec![shaped]);
    assert!(rt.tree_pass(&mut host).complete());
    assert_eq!(state_of(&rt, 1), 0);
}

#[test]
fn unknown_inputs_halt_instead_of_counting_as_outside() {
    let mut host = FakeHost {
        point: None,
        ..FakeHost::default()
    };
    let mut rt = generic_at(1.0, [0.0; 3], 0);
    let report = rt.tree_pass(&mut host);
    assert_eq!(
        report.halted,
        Some(Halt {
            trigger: id(1),
            reason: Pending::Unavailable("trigger reference point")
        })
    );

    let mut host = FakeHost {
        room: None,
        ..FakeHost::default()
    };
    let report = rt.tree_pass(&mut host);
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::Unavailable("room visibility")
    );

    let mut underived = seed(1, TriggerKind::Generic);
    underived.radius_squared_bits = None;
    let mut rt = runtime(vec![underived]);
    let report = rt.tree_pass(&mut FakeHost::default());
    assert_eq!(
        report.halted.unwrap().reason,
        Pending::NotDerived("radius squared")
    );
}
