use crate::{combat::Board, movement::barrier::hold};

/// A closed door across the way along z.
const DOOR: Board = Board {
    low: [-1., 0., 9.95],
    high: [1., 2., 10.05],
};

fn go(from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    hold(&DOOR, 0.25, 1.65, from, to)
}

#[test]
fn a_door_stops_the_body_at_its_face_and_lets_it_slide() {
    let stopped = go([0., 0., 9.5], [0.3, 0., 9.9]);
    assert_eq!(stopped, [0.3, 0., 9.95 - 0.25]);
    // Pushing on from the face stays there, along it or not.
    assert_eq!(go(stopped, [0.4, 0., 9.8]), [0.4, 0., 9.95 - 0.25]);
    assert_eq!(go(stopped, [0.6, 0., stopped[2]]), [0.6, 0., stopped[2]]);
    assert_eq!(go(stopped, [0.3, 0., 9.6]), [0.3, 0., 9.6]);
    // A long step does not jump through, from either side.
    assert_eq!(go([0., 0., 9.], [0., 0., 12.])[2], 9.95 - 0.25);
    assert_eq!(go([0., 0., 11.], [0., 0., 8.])[2], 10.05 + 0.25);
}

#[test]
fn the_edge_of_a_door_stops_sideways_motion_only() {
    assert_eq!(go([-2., 0., 10.], [0., 0., 10.1]), [-1.25, 0., 10.1]);
    assert_eq!(go([-2., 0., 9.], [-2., 0., 11.]), [-2., 0., 11.]);
    // Passing the corner without touching it.
    assert_eq!(go([-2., 0., 10.], [-1.3, 0., 11.]), [-1.3, 0., 11.]);
}

#[test]
fn a_body_inside_above_or_below_moves_freely() {
    assert_eq!(go([0., 0., 10.], [0., 0., 10.2]), [0., 0., 10.2]);
    assert_eq!(go([0., 2., 9.], [0., 2., 11.]), [0., 2., 11.]);
    assert_eq!(go([0., -1.65, 9.], [0., -1.65, 11.]), [0., -1.65, 11.]);
    assert_eq!(go([0., 0., 9.], [0., 0., 9.]), [0., 0., 9.]);
}
