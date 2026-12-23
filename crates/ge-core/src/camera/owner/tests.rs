use super::*;

fn item() -> ItemTransform {
    ItemTransform {
        flags: 0x13,
        rotation_order: 3,
        rotation: [0.0, std::f32::consts::FRAC_PI_2, 0.0, 0.0],
        scale: [1.0; 4],
        position: [4.0, 5.0, 6.0, 0.0],
    }
}

fn close(value: f32, expected: f32) -> bool {
    (value - expected).abs() < 1e-5
}

#[test]
fn root_matrix_places_yaw_rotation_at_the_position() {
    let matrix = root_item_matrix(&item()).unwrap();
    // A quarter turn about +Y sends +Z to +X and +X to -Z.
    assert!(close(matrix[0], 0.0) && close(matrix[2], -1.0));
    assert!(close(matrix[8], 1.0) && close(matrix[10], 0.0));
    assert_eq!(&matrix[12..16], &[4.0, 5.0, 6.0, 1.0]);
}

#[test]
fn scale_applies_per_column_only_past_the_tolerance() {
    let mut near = item();
    near.scale = [1.0005, 1.0, 1.0, 1.0];
    assert_eq!(
        root_item_matrix(&near).unwrap(),
        root_item_matrix(&item()).unwrap()
    );
    let mut large = item();
    large.scale = [2.0, 3.0, 4.0, 1.0];
    let base = root_item_matrix(&item()).unwrap();
    let matrix = root_item_matrix(&large).unwrap();
    for lane in 0..4 {
        assert_eq!(matrix[lane], base[lane] * 2.0);
        assert_eq!(matrix[4 + lane], base[4 + lane] * 3.0);
        assert_eq!(matrix[8 + lane], base[8 + lane] * 4.0);
    }
    assert_eq!(matrix[12..], base[12..]);
    large.flags &= !APPLY_SCALE;
    assert_eq!(root_item_matrix(&large).unwrap(), base);
}

#[test]
fn unsupported_transforms_stay_unresolved() {
    let mut attached = item();
    attached.flags |= 4;
    assert!(root_item_matrix(&attached).is_err());
    let mut copied = item();
    copied.flags &= !1;
    assert!(root_item_matrix(&copied).is_err());
    let mut order = item();
    order.rotation_order = 6;
    assert!(root_item_matrix(&order).is_err());
    let mut position = item();
    position.position[0] = f32::NAN;
    assert!(root_item_matrix(&position).is_err());
}
