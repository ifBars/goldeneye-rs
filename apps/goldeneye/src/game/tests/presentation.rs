use crate::game::presentation::{AimPoint, CameraSnapshot, CameraSource};

#[test]
fn gameplay_projection_requires_a_supplied_camera_snapshot() {
    assert!(CameraSnapshot::developer_probe(&[]).unwrap().is_none());
    let camera = CameraSnapshot::developer_probe(&[20.0, 12.0, 30.0, 0.0, 3.0, 0.0, 55.0])
        .unwrap()
        .unwrap();
    assert_eq!(camera.source, CameraSource::DeveloperProbe);
    assert!(
        camera
            .view_projection(16.0 / 9.0)
            .unwrap()
            .iter()
            .all(|value| value.is_finite())
    );
    assert!(CameraSnapshot::developer_probe(&[0.0; 7]).is_err());
}

#[test]
fn startpoint_probe_uses_authored_height_and_forward_yaw_without_becoming_live() {
    let camera = CameraSnapshot::developer_startpoint_probe(ge_core::mission::spawn::Pose {
        position_bits: [2.0f32.to_bits(), 1.0f32.to_bits(), (-3.0f32).to_bits(), 0],
        rotation_bits: [0, std::f32::consts::FRAC_PI_2.to_bits(), 0, 0],
        rotation_mode: 3,
    })
    .unwrap();
    assert_eq!(camera.source, CameraSource::DeveloperProbe);
    assert_eq!(camera.view.eye, [2.0, 2.6, -3.0]);
    assert!((camera.view.target[0] - 12.0).abs() < 0.000_001);
    assert_eq!(camera.view.target[1], 2.6);
    assert!((camera.view.target[2] - -3.0).abs() < 0.000_001);
}

#[test]
fn the_aim_point_projects_right_and_up_at_any_heading() {
    for yaw in [0.0f32, 1.0, 2.5, -2.0] {
        for pitch in [-0.6f32, 0.0, 0.6] {
            let camera = CameraSnapshot::developer_probe(&[
                4.0,
                2.0,
                -3.0,
                4.0 + pitch.cos() * yaw.sin(),
                2.0 + pitch.sin(),
                -3.0 + pitch.cos() * yaw.cos(),
                55.0,
            ])
            .unwrap()
            .unwrap();
            let at = |angles| {
                AimPoint::Angles(angles)
                    .on_screen(&camera, 4.0 / 3.0)
                    .unwrap()
                    .unwrap()
            };
            let centre = at([0.0; 2]);
            assert!(centre.iter().all(|v| (v - 0.5).abs() < 1e-3), "{centre:?}");
            let right = at([0.1, 0.0]);
            assert!(right[0] > 0.52, "{yaw} {pitch} {right:?}");
            let up = at([0.0, 0.1]);
            assert!(up[1] < 0.46 && (up[0] - 0.5).abs() < 1e-3, "{up:?}");
        }
    }
}

#[test]
fn an_aim_point_behind_the_view_is_not_drawn() {
    let camera = CameraSnapshot::developer_probe(&[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 55.0])
        .unwrap()
        .unwrap();
    let behind = AimPoint::Angles([3.0, 0.0]);
    assert_eq!(behind.on_screen(&camera, 1.0).unwrap(), None);
    let pointer = AimPoint::Screen([0.25, 0.75]);
    assert_eq!(pointer.on_screen(&camera, 1.0).unwrap(), Some([0.25, 0.75]));
}

#[test]
fn a_shot_direction_lands_back_on_the_aim_point() {
    let camera = CameraSnapshot::developer_probe(&[4.0, 2.0, -3.0, 9.0, 1.0, -7.0, 55.0])
        .unwrap()
        .unwrap();
    for aspect in [16.0 / 9.0, 8.0 / 9.0] {
        for point in [[0.5, 0.5], [0.2, 0.7], [0.9, 0.1]] {
            let direction = AimPoint::Screen(point).direction(&camera, aspect).unwrap();
            let length = direction.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((length - 1.0).abs() < 1e-5);
            let ahead = std::array::from_fn(|i| camera.view.eye[i] + direction[i] * 30.0);
            let back = camera.project(ahead, aspect).unwrap().unwrap();
            assert!(
                (0..2).all(|i| (back[i] - point[i]).abs() < 1e-3),
                "{point:?} {back:?}"
            );
        }
        let centre = AimPoint::Screen([0.5; 2])
            .direction(&camera, aspect)
            .unwrap();
        let angles = AimPoint::Angles([0.0; 2])
            .direction(&camera, aspect)
            .unwrap();
        assert!((0..3).all(|i| (centre[i] - angles[i]).abs() < 1e-3));
    }
}

#[test]
fn zoom_scales_the_view_and_leaves_an_unzoomed_one_alone() {
    let camera = CameraSnapshot::developer_probe(&[0., 0., 0., 0., 0., 1., 49.])
        .unwrap()
        .unwrap();
    assert_eq!(camera.zoomed(1.), camera);
    let low = camera.lowered(0.5).view;
    assert_eq!((low.eye[1], low.target[1]), (-0.5, -0.5));
    let half = |degrees: f32| (degrees.to_radians() * 0.5).tan();
    let zoom = half(30.) / half(49.);
    assert!((camera.zoomed(zoom).view.fov_degrees - 30.).abs() < 1e-3);
    // Zooming half of a split screen keeps the same ratio.
    let split = camera.for_split(ge_core::versus::SplitLayout::TopBottom);
    let ratio = half(split.zoomed(zoom).view.fov_degrees) / half(split.view.fov_degrees);
    assert!((ratio - zoom).abs() < 1e-5);
}
