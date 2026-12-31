use super::*;
use ge_core::movement::body::CONTACT_GROUND;

const DT: f32 = 0.05;
/// The velocity of a runner who fell off an edge.
const RUN: Vec4 = [4., -10., 1., 0.];

fn body(contact: u16, speed: f32) -> PathBody {
    PathBody {
        flags: 0,
        contact,
        snapshot_position: ZERO,
        snapshot_rotation: ZERO,
        snapshot_displacement: ZERO,
        snapshot_rotation_delta: ZERO,
        field_9c: ZERO,
        applied_displacement: ZERO,
        displacement: ZERO,
        rotation_delta: ZERO,
        pending_displacement: ZERO,
        push_out: ZERO,
        field_fc: ZERO,
        correction: ZERO,
        rotation_correction: ZERO,
        field_12c: ZERO,
        field_13c: ZERO,
        vertical_speed: speed,
        gravity: 30.,
        rest_reference_y: 0.,
        rest_frames: 0,
        contact_depth: 0.,
        countdown: 0,
        previous_contact: 0,
        moved: 0,
        ground_latch: 0,
        touch_latch: 0,
        byte_1fd: 0,
        tracks_contact_depth: 0,
    }
}

/// Falls `units` at 10 units per second, then lands.
fn drop(fall: &mut LiveFall, units: f32) {
    for _ in 0..(units / (10. * DT)).round() as usize {
        fall.observe(&body(0, -10.), RUN, DT);
    }
    fall.observe(&body(CONTACT_GROUND, 0.), ZERO, DT);
}

#[test]
fn a_small_drop_keeps_the_player_on_foot() {
    let mut fall = LiveFall::default();
    for _ in 0..2 {
        fall.observe(&body(0, -10.), RUN, DT);
        assert_eq!(fall.displacement(DT), None);
    }
}

#[test]
fn a_longer_fall_keeps_the_velocity_it_started_with() {
    let mut fall = LiveFall::default();
    for _ in 0..3 {
        fall.observe(&body(0, -10.), RUN, DT);
    }
    assert_eq!(fall.displacement(0.5), Some([2., 0., 0.5, 0.]));
    fall.observe(&body(0, -10.), [-9., -10., -9., 0.], DT);
    assert_eq!(fall.displacement(0.5), Some([2., 0., 0.5, 0.]));
    fall.observe(&body(CONTACT_GROUND, 0.), ZERO, DT);
    assert_eq!(fall.displacement(0.5), None);
}

#[test]
fn damage_starts_past_two_units_and_is_taken_once() {
    let mut fall = LiveFall::default();
    drop(&mut fall, 2.);
    assert_eq!(fall.take_damage(), None);
    drop(&mut fall, 7.);
    let damage = fall.take_damage().unwrap();
    assert!((damage - 0.5).abs() < 1e-4, "{damage}");
    assert_eq!(fall.take_damage(), None);
}

#[test]
fn a_very_long_fall_kills_once_before_landing() {
    let mut fall = LiveFall::default();
    for _ in 0..100 {
        fall.observe(&body(0, -10.), RUN, DT);
    }
    assert_eq!(fall.take_damage(), Some(1.));
    drop(&mut fall, 5.);
    assert_eq!(fall.take_damage(), None);
}

#[test]
fn a_moved_player_forgets_the_fall() {
    let mut fall = LiveFall::default();
    for _ in 0..20 {
        fall.observe(&body(0, -10.), RUN, DT);
    }
    fall.restart();
    drop(&mut fall, 1.);
    assert_eq!(fall.take_damage(), None);
}

#[test]
fn only_a_real_fall_lands_and_a_deep_one_lands_hard() {
    let mut fall = LiveFall::default();
    drop(&mut fall, 1.);
    assert_eq!(fall.take_landing(), None);
    drop(&mut fall, 1.5);
    assert_eq!(fall.take_landing(), Some(Landing { hard: false }));
    drop(&mut fall, 4.);
    assert_eq!(fall.take_landing(), Some(Landing { hard: true }));
    assert_eq!(fall.take_landing(), None);
}

#[test]
fn a_slope_without_ground_contact_is_not_a_fall() {
    let mut fall = LiveFall::default();
    // Climbing, then held in place, while the vertical speed runs away.
    for frame in 0..200_u8 {
        let up = if frame < 100 { 1. } else { 0. };
        let speed = -30. * DT * f32::from(frame);
        fall.observe(&body(0, speed), [2., up, 0., 0.], DT);
        assert!(!fall.falling());
    }
    fall.observe(&body(CONTACT_GROUND, 0.), ZERO, DT);
    assert_eq!(fall.take_damage(), None);
}
