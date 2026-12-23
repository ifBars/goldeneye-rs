use crate::game::presentation::{CameraSnapshot, CameraSource};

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
