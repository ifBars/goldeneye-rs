use super::*;
use std::{collections::BTreeSet, f32::consts::PI};

fn pose(x: f32, z: f32, yaw: f32) -> Pose {
    Pose {
        position: [x, 0., z],
        yaw,
    }
}

/// Every z coordinate the chooser returns over many draws.
fn chosen(poses: &[Pose], living: &[Pose]) -> BTreeSet<i32> {
    let mut chooser = Chooser::new(poses.to_vec(), 5).unwrap();
    (0..64)
        .map(|_| chooser.choose(living).position[2] as i32)
        .collect()
}

#[test]
fn far_and_unseen_points_come_first_and_all_of_them_are_used() {
    let enemy = pose(0., 0., 0.);
    let poses = [
        pose(0., 10., 0.),  // In front of the enemy.
        pose(0., -10., PI), // Behind it, but near.
        pose(0., -16., PI), // Behind and far.
        pose(0., 40., 0.),  // In front, but beyond sight.
    ];
    assert_eq!(chosen(&poses, &[enemy]), BTreeSet::from([-16, 40]));
    assert_eq!(chosen(&poses[..2], &[enemy]), BTreeSet::from([-10]));
}

#[test]
fn a_spawn_facing_a_near_enemy_counts_as_seen() {
    let enemy = pose(0., 0., 0.);
    let poses = [pose(0., -10., 0.), pose(0., -12., PI)];
    assert_eq!(chosen(&poses, &[enemy]), BTreeSet::from([-12]));
}

#[test]
fn seen_points_fall_back_to_far_then_to_any_unoccupied() {
    let enemy = pose(0., 0., 0.);
    let poses = [pose(0., 3., 0.), pose(0., 8., 0.), pose(0., 18., 0.)];
    assert_eq!(chosen(&poses, &[enemy]), BTreeSet::from([18]));
    assert_eq!(chosen(&poses[..2], &[enemy]), BTreeSet::from([8]));
    // With every point occupied a player still spawns somewhere.
    assert_eq!(chosen(&poses[..1], &[enemy]), BTreeSet::from([3]));
}

#[test]
fn another_floor_is_neither_occupied_nor_near() {
    let above = Pose {
        position: [0., 5., 0.],
        yaw: PI,
    };
    let poses = [pose(0., 1., 0.), pose(0., 60., 0.)];
    assert_eq!(chosen(&poses, &[above]), BTreeSet::from([1, 60]));
}

#[test]
fn an_empty_map_uses_every_point() {
    let poses = [pose(0., 0., 0.), pose(0., 1., 0.), pose(0., 2., 0.)];
    assert_eq!(chosen(&poses, &[]).len(), 3);
}
