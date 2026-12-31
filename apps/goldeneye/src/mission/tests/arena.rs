use super::*;
use crate::mission::fixtures::{Point, startpoint_resource};

#[test]
fn poses_keep_rows_whose_first_property_is_zero_or_absent() {
    let point = |id, x: f32| Point {
        id,
        flags: 1,
        position: [x, 2., 3.].map(f32::to_bits),
        rotation: [0., 1.5, 0.].map(f32::to_bits),
    };
    let context = MissionContext::maps_from_resource(startpoint_resource(
        0x01a2_00a5,
        0x0500_00a5,
        &[point(None, 1.), point(Some(1), 5.), point(Some(0), 9.)],
    ));
    // The shared fixture writes StartPoint rows; SpawnPoint rows pack the same.
    let found = poses(&context, startpoints::START_POINT_TYPE).unwrap();
    assert_eq!(
        found,
        [1., 9.].map(|x| Pose {
            position: [x, 2., 3.],
            yaw: 1.5
        })
    );
    assert!(spawn_poses(&context).unwrap().is_empty());
}
