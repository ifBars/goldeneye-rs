use super::*;
use crate::animation::transform;

const IDENTITY_ROTATION: [u32; 4] = [0, 0, 0, 0x3f80_0000];

fn quarter() -> f32 {
    std::f32::consts::FRAC_PI_2
}

#[test]
fn identity_bone_rotates_about_the_given_axis() {
    let model = transform::quaternion_matrix(IDENTITY_ROTATION);
    let out = rotate_about_model_axis(IDENTITY_ROTATION, &model, [1.0, 0.0, 0.0], quarter())
        .unwrap()
        .map(f32::from_bits);
    let half = quarter() / 2.0;
    assert!((out[0] - half.sin()).abs() < 1e-6 && (out[3] - half.cos()).abs() < 1e-6);
    assert!(out[1].abs() < 1e-6 && out[2].abs() < 1e-6);
}

#[test]
fn a_turned_bone_receives_the_axis_in_its_own_frame() {
    // A bone turned a quarter about +Y has a model x axis along its own -z or
    // +z, so a model-x aim turns it about its local z.
    let half = quarter() / 2.0;
    let local = [0.0, half.sin(), 0.0, half.cos()].map(f32::to_bits);
    let model = transform::quaternion_matrix(local);
    let out = rotate_about_model_axis(local, &model, [1.0, 0.0, 0.0], 0.2)
        .unwrap()
        .map(f32::from_bits);
    // The aim is a pure rotation about model x applied to the posed bone.
    let turned = transform::quaternion_matrix(out.map(f32::to_bits)).map(f32::from_bits);
    let before = model.map(f32::from_bits);
    for row in 0..3 {
        assert!(
            (turned[row * 4] - before[row * 4]).abs() < 1e-5,
            "row {row}"
        );
    }
}
