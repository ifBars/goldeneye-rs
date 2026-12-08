use super::*;

fn request(percent: f32) -> ShakeRequest {
    ShakeRequest {
        percent,
        attack: 1.0,
        sustain: 2.0,
        decay: 4.0,
        inner_radius: 2.0,
        outer_radius: 6.0,
    }
}

const TICK: ShakeTick = ShakeTick {
    app_state_four: false,
    step: 0.5,
    step_scale: 1.0,
};

fn absent(_: SourceOwner) -> Option<[f32; 4]> {
    None
}

#[test]
fn zeroed_table_has_no_active_source_or_intensity() {
    let table = ShakeSourceTable::zeroed();
    assert!(table.slots().iter().all(|slot| !slot.active));
    let intensities = table.proximity_intensities(Some([0.0; 4]), absent).unwrap();
    assert_eq!(intensities, [None; PROXIMITY_SOURCE_COUNT]);
}

#[test]
fn add_fills_first_inactive_slot_and_clamps_strength() {
    let mut table = ShakeSourceTable::zeroed();
    assert_eq!(table.add(None, request(50.0)), Ok(0));
    let owner = SourceOwner(7);
    assert_eq!(table.add(Some(owner), request(250.0)), Ok(1));
    let slots = table.slots();
    assert_eq!(slots[0].strength, 0.5);
    assert!(slots[0].active && slots[0].owner.is_none());
    assert_eq!(slots[0].duration, 4.0 + (1.0 + 2.0));
    assert_eq!(slots[1].strength, 1.0);
    assert_eq!(slots[1].owner, Some(owner));
}

#[test]
fn nonpositive_strength_writes_inactive_slot_without_owner() {
    let mut table = ShakeSourceTable::zeroed();
    assert_eq!(table.add(Some(SourceOwner(3)), request(0.0)), Ok(0));
    let slot = table.slots()[0];
    assert!(!slot.active);
    assert_eq!(slot.owner, None);
    assert_eq!(slot.attack, 1.0);
    // NaN is unordered: it continues to the active path and clamps to one.
    assert_eq!(table.add(None, request(f32::NAN)), Ok(0));
    assert!(table.slots()[0].active);
    assert_eq!(table.slots()[0].strength, 1.0);
}

#[test]
fn full_table_is_unresolved_instead_of_evicting() {
    let mut table = ShakeSourceTable::zeroed();
    for expected in 0..PROXIMITY_SOURCE_COUNT {
        assert_eq!(table.add(None, request(10.0)), Ok(expected));
    }
    assert_eq!(
        table.add(None, request(10.0)),
        Err(ShakeSourceUnresolved::TableFull)
    );
    table.clear();
    assert!(table.slots().iter().all(|slot| !slot.active));
    // Clear touches only the active bytes.
    assert_eq!(table.slots()[3].strength, 0.1);
}

#[test]
fn tick_follows_attack_sustain_decay_envelope_then_expires() {
    let mut table = ShakeSourceTable::zeroed();
    table.add(None, request(100.0)).unwrap();
    let mut seen = Vec::new();
    for _ in 0..15 {
        table.tick(TICK, absent);
        let slot = table.slots()[0];
        seen.push((slot.active, slot.elapsed, slot.current));
    }
    assert_eq!(seen[0], (true, 0.5, 0.5));
    assert_eq!(seen[1], (true, 1.0, 1.0));
    assert_eq!(seen[5], (true, 3.0, 1.0));
    assert_eq!(seen[7], (true, 4.0, 0.75));
    assert_eq!(seen[13], (true, 7.0, 0.0));
    // Elapsed 7.5 exceeds the duration: the slot deactivates before the
    // envelope runs, keeping its previous current value.
    assert_eq!(seen[14], (false, 7.5, 0.0));
}

#[test]
fn app_state_four_skips_the_tick() {
    let mut table = ShakeSourceTable::zeroed();
    table.add(None, request(100.0)).unwrap();
    table.mark_selected(0);
    table.tick(
        ShakeTick {
            app_state_four: true,
            ..TICK
        },
        absent,
    );
    assert_eq!(table.slots()[0].elapsed, 0.0);
    assert!(table.slots()[0].selected);
    table.tick(TICK, absent);
    assert!(!table.slots()[0].selected);
}

#[test]
fn owner_position_refreshes_or_marks_the_source_lost() {
    let mut table = ShakeSourceTable::zeroed();
    let owner = SourceOwner(9);
    table.add(Some(owner), request(100.0)).unwrap();
    table.tick(TICK, |_| Some([1.0, 2.0, 3.0, 0.0]));
    assert_eq!(table.slots()[0].position, [1.0, 2.0, 3.0, 0.0]);
    table.tick(TICK, absent);
    let slot = table.slots()[0];
    assert!(slot.owner_lost && slot.owner.is_none());
    assert_eq!(slot.position, [1.0, 2.0, 3.0, 0.0]);
}

#[test]
fn intensity_attenuates_between_inner_and_outer_radius() {
    let mut table = ShakeSourceTable::zeroed();
    let owner = SourceOwner(1);
    table.add(Some(owner), request(100.0)).unwrap();
    table.tick(TICK, |_| Some([0.0; 4]));
    table.tick(TICK, |_| Some([0.0; 4]));
    assert_eq!(table.slots()[0].current, 1.0);
    let at = |x: f32| {
        table
            .proximity_intensities(Some([x, 0.0, 0.0, 0.0]), |_| Some([0.0; 4]))
            .unwrap()[0]
            .unwrap()
    };
    assert_eq!(at(1.0), 1.0);
    assert_eq!(at(4.0), 0.5);
    assert_eq!(at(6.0), 0.0);
    assert_eq!(at(7.0), 0.0);
    assert_eq!(
        table.proximity_intensities(Some([0.0; 4]), absent),
        Err(ShakeSourceUnresolved::OwnerPositionMissing(0))
    );
    // A NULL listener returns the envelope without a distance test.
    assert_eq!(
        table.proximity_intensities(None, absent).unwrap()[0],
        Some(1.0)
    );
}

#[test]
fn ownerless_source_is_global_until_an_owner_is_lost() {
    let mut table = ShakeSourceTable::zeroed();
    table.add(None, request(100.0)).unwrap();
    table.tick(TICK, absent);
    let far = Some([100.0, 0.0, 0.0, 0.0]);
    assert_eq!(
        table.proximity_intensities(far, absent).unwrap()[0],
        Some(0.5)
    );

    let mut lost = ShakeSourceTable::zeroed();
    lost.add(Some(SourceOwner(2)), request(100.0)).unwrap();
    lost.tick(TICK, |_| Some([0.0; 4]));
    lost.tick(TICK, absent);
    // Lost owner: attenuated against the retained last position.
    assert_eq!(
        lost.proximity_intensities(far, absent).unwrap()[0],
        Some(0.0)
    );
}
