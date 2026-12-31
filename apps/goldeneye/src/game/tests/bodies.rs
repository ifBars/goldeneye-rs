use super::*;

const SHAPE: PhysicsShape = PhysicsShape::Capsule {
    point: [0., 0.35, 0., 0.],
    segment: [0., 1., 0., 0.],
    radius: 0.35,
};
const FRAME: f32 = 1. / 60.;

fn gap(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

#[test]
fn walking_into_someone_stops_or_slides_at_their_body() {
    let other = [0.; 3];
    let head_on = keep_apart([0., 0., -0.72], [0., 0., -0.6], other, &SHAPE, FRAME, false);
    assert!((gap(head_on, other) - 0.7).abs() < 1e-5);
    // A glancing walk goes on around them.
    let mut at = [0.1, 0., -0.75];
    for _ in 0..60 {
        at = keep_apart(at, [at[0], 0., at[2] + 0.05], other, &SHAPE, FRAME, false);
        assert!(gap(at, other) > 0.699);
    }
    assert!(at[2] > 0.7);
}

#[test]
fn overlapping_players_part_slowly_and_can_always_walk_away() {
    let other = [0.; 3];
    let mut at = [0.1, 0., 0.];
    let first = keep_apart(at, at, other, &SHAPE, FRAME, false);
    assert!((gap(first, other) - 0.125).abs() < 1e-5);
    for _ in 0..60 {
        at = keep_apart(at, at, other, &SHAPE, FRAME, false);
    }
    assert!((gap(at, other) - 0.7).abs() < 1e-5);
    let away = [0.3, 0., 0.];
    assert_eq!(
        keep_apart([0.1, 0., 0.], away, other, &SHAPE, FRAME, false),
        away
    );
    // The self-playing match starts both players in one spot.
    let step = [0., 0., 0.06];
    let left = keep_apart(other, step, other, &SHAPE, FRAME, false);
    assert_eq!((left[0], left[2] >= 0.06), (0., true));
    assert_eq!(keep_apart(other, other, other, &SHAPE, FRAME, false), other);
    let mut yielding = other;
    for _ in 0..60 {
        yielding = keep_apart(yielding, yielding, other, &SHAPE, FRAME, true);
    }
    assert!((gap(yielding, other) - 0.7).abs() < 1e-5);
}

#[test]
fn players_on_different_floors_do_not_touch() {
    let above = [0., 3., 0.1];
    assert_eq!(
        keep_apart(above, above, [0.; 3], &SHAPE, FRAME, false),
        above
    );
}
