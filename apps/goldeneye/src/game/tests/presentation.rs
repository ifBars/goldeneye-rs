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
