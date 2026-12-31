use super::*;
use crate::animation::skeleton::{BoneInput, Budget, LocalPose};

const TURN: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// A root at (0, 1, 0) with a child two units along X.
fn pose(rotations: [[f32; 4]; 2]) -> Skeleton {
    let input = |parent| BoneInput {
        parent,
        range_end: 1,
        auxiliary_raw: [0; 2],
    };
    let budget = Budget {
        bones: 2,
        parent_visits: 8,
    };
    let mut skeleton = Skeleton::initialize(&[input(ROOT_PARENT), input(0)], budget).unwrap();
    let local = |translation: [f32; 4], rotation: [f32; 4]| LocalPose {
        translation_bits: translation.map(f32::to_bits),
        quaternion_bits: rotation.map(f32::to_bits),
    };
    skeleton
        .commit_local_pose(
            &[
                local([0., 1., 0., 1.], rotations[0]),
                local([2., 0., 0., 1.], rotations[1]),
            ],
            None,
            2,
        )
        .unwrap();
    skeleton
}
const JOINTS: [[f32; 3]; 2] = [[0., 1., 0.], [2., 1., 0.]];
const IDENTITY: [f32; 4] = [0., 0., 0., 1.];
/// A quarter turn about Z that takes +X to +Y.
const QUARTER: [f32; 4] = [0., 0., TURN, TURN];

fn close(actual: [f32; 3], expected: [f32; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-5, "{actual:?} != {expected:?}");
    }
}

#[test]
fn the_bind_pose_leaves_positions_in_place() {
    let palette = palette(&pose([IDENTITY; 2]), &JOINTS).unwrap();
    let bind = [2.5, 0.25, -3.0];
    close(
        position(&palette, [0, 1], [0.25, 0.75], bind).unwrap(),
        bind,
    );
}

#[test]
fn a_bone_turns_positions_about_its_own_joint() {
    let palette = palette(&pose([IDENTITY, QUARTER]), &JOINTS).unwrap();
    let bind = [3., 1., 0.];
    close(
        position(&palette, [1, 1], [1., 0.], bind).unwrap(),
        [2., 2., 0.],
    );
    // The joint itself stays put, so both bones agree there.
    close(
        position(&palette, [0, 1], [0.5, 0.5], JOINTS[1]).unwrap(),
        JOINTS[1],
    );
    close(
        position(&palette, [0, 1], [0.5, 0.5], bind).unwrap(),
        [2.5, 1.5, 0.],
    );
}

#[test]
fn children_inherit_their_parents_turn() {
    let palette = palette(&pose([QUARTER, IDENTITY]), &JOINTS).unwrap();
    close(
        position(&palette, [1, 1], [1., 0.], [3., 1., 0.]).unwrap(),
        [0., 4., 0.],
    );
}

#[test]
fn mismatched_inputs_are_errors_and_unweighted_lanes_are_unread() {
    let skeleton = pose([IDENTITY; 2]);
    assert!(palette(&skeleton, &JOINTS[..1]).is_err());
    let palette = palette(&skeleton, &JOINTS).unwrap();
    assert!(position(&palette, [0, 9], [0.5, 0.5], [0.; 3]).is_err());
    assert!(position(&palette, [0, 9], [1., 0.], [0.; 3]).is_ok());
}
