use super::trig::sin_cos;
use super::*;

const IDENTITY: [f32; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];
const QUATERNION_IDENTITY: [f32; 4] = [0., 0., 0., 1.];

fn translation(x: f32, y: f32, z: f32) -> [f32; 16] {
    let mut matrix = IDENTITY;
    matrix[12..15].copy_from_slice(&[x, y, z]);
    matrix
}

fn state(
    flags_raw: u8,
    pose_flags_raw: u8,
    cache_valid_raw: u8,
    cached: Option<[f32; 16]>,
) -> PoseState {
    PoseState {
        flags_raw,
        pose_flags_raw,
        cache_valid_raw,
        cached_matrix: cached,
    }
}

fn placed(translation: [f32; 3]) -> PoseInputs {
    PoseInputs {
        rotation_mode: Some(0),
        rotation: Some(QUATERNION_IDENTITY),
        translation: Some(translation),
        ..PoseInputs::default()
    }
}

fn near(actual: f32, expected: f32, tolerance: f32) -> bool {
    (actual - expected).abs() <= tolerance
}

#[test]
fn cache_hit_reads_no_inputs_and_propagates_low_flags() {
    let cached = translation(7., 8., 9.);
    let mut pose = state(0x02, 0, 1, Some(cached));
    let mut context = 0x100;
    // Empty inputs and no parent: a hit must not consume either.
    let result = resolve(&mut pose, &PoseInputs::default(), None, &mut context).unwrap();
    assert!(!result.recomputed);
    assert_eq!(result.matrix, cached);
    assert_eq!(context, 0x102);
    assert_eq!(pose.pose_flags_raw, 0);
}

#[test]
fn cache_hit_without_retained_matrix_is_an_error_not_identity() {
    let mut pose = state(0, 0, 1, None);
    let mut context = 0;
    assert!(
        resolve(
            &mut pose,
            &PoseInputs::default(),
            Some(&IDENTITY),
            &mut context
        )
        .is_err()
    );
    assert_eq!(context, 0);
}

#[test]
fn unplaced_recompute_copies_parent_and_commits_cache() {
    let parent = translation(1., 2., 3.);
    let mut pose = state(0, 0, 0, None);
    let mut context = 0;
    let result = resolve(
        &mut pose,
        &PoseInputs::default(),
        Some(&parent),
        &mut context,
    )
    .unwrap();
    assert!(result.recomputed);
    assert_eq!(result.matrix, parent);
    assert_eq!(pose.cached_matrix, Some(parent));
    assert_eq!(pose.cache_valid_raw, 1);
    assert_eq!(pose.pose_flags_raw, 0x20);
    assert_eq!(context, 0x80);
}

#[test]
fn sticky_context_bit_forces_recompute_of_a_valid_cache() {
    let parent = translation(4., 5., 6.);
    let mut pose = state(0, 0, 1, Some(IDENTITY));
    let mut context = 0x80;
    let result = resolve(
        &mut pose,
        &PoseInputs::default(),
        Some(&parent),
        &mut context,
    )
    .unwrap();
    assert!(result.recomputed);
    assert_eq!(result.matrix, parent);
}

#[test]
fn unplaced_recompute_requires_a_parent() {
    let mut pose = state(0, 0, 0, None);
    let mut context = 0;
    assert!(resolve(&mut pose, &PoseInputs::default(), None, &mut context).is_err());
    assert_eq!(pose.cache_valid_raw, 0);
    assert_eq!(context, 0);
}

#[test]
fn placed_translation_composes_under_parent() {
    let parent = translation(10., 20., 30.);
    let mut pose = state(1, 0, 0, None);
    let mut context = 0;
    let result = resolve(
        &mut pose,
        &placed([1., 2., 3.]),
        Some(&parent),
        &mut context,
    )
    .unwrap();
    assert_eq!(result.matrix, translation(11., 22., 33.));
    assert_eq!(context, 0x81);
}

#[test]
fn force_flag_overrides_cache_and_implies_placement() {
    let mut pose = state(0, 0x10, 1, Some(translation(9., 9., 9.)));
    let mut context = 0;
    let result = resolve(
        &mut pose,
        &placed([1., 0., 0.]),
        Some(&IDENTITY),
        &mut context,
    )
    .unwrap();
    assert!(result.recomputed);
    assert_eq!(result.matrix, translation(1., 0., 0.));
    assert_eq!(pose.pose_flags_raw, 0x30);
    assert_eq!(context, 0x81);
}

#[test]
fn scale_inside_tolerance_is_skipped_and_outside_is_applied() {
    let mut inputs = placed([0., 0., 0.]);
    inputs.scale = Some([1.0005, 1., 1., 1.]);
    let mut pose = state(3, 0, 0, None);
    let mut context = 0;
    let skipped = resolve(&mut pose, &inputs, Some(&IDENTITY), &mut context).unwrap();
    assert_eq!(skipped.matrix, IDENTITY);

    inputs.scale = Some([2., 3., 4., 1.]);
    let mut pose = state(3, 0, 0, None);
    let applied = resolve(&mut pose, &inputs, Some(&IDENTITY), &mut context).unwrap();
    let mut expected = IDENTITY;
    expected[0] = 2.;
    expected[5] = 3.;
    expected[10] = 4.;
    assert_eq!(applied.matrix, expected);
}

#[test]
fn scale_is_unread_without_its_flag() {
    let mut inputs = placed([0., 0., 0.]);
    inputs.scale = Some([f32::NAN; 4]);
    let mut pose = state(1, 0, 0, None);
    let mut context = 0;
    assert!(resolve(&mut pose, &inputs, Some(&IDENTITY), &mut context).is_ok());
}

#[test]
fn extra_parent_alone_skips_incoming_parent() {
    let mut inputs = placed([1., 0., 0.]);
    inputs.extra_parent = Some(translation(5., 0., 0.));
    let mut pose = state(1 | 4, 0, 1, Some(IDENTITY));
    let mut context = 0;
    // Flag 4 forces recompute despite a valid cache, and no parent is read.
    let result = resolve(&mut pose, &inputs, None, &mut context).unwrap();
    assert!(result.recomputed);
    assert_eq!(result.matrix, translation(6., 0., 0.));
    assert_eq!(context, 0x85);
}

#[test]
fn extra_parent_with_flag_eight_also_applies_incoming_parent() {
    let mut inputs = placed([1., 0., 0.]);
    inputs.extra_parent = Some(translation(5., 0., 0.));
    let parent = translation(0., 10., 0.);
    let mut pose = state(1 | 8, 0, 0, None);
    let mut context = 0;
    let result = resolve(&mut pose, &inputs, Some(&parent), &mut context).unwrap();
    assert_eq!(result.matrix, translation(6., 10., 0.));
    let mut missing = state(1 | 8, 0, 0, None);
    assert!(resolve(&mut missing, &inputs, None, &mut 0).is_err());
}

#[test]
fn failed_reconstruction_commits_no_state_or_context() {
    let mut inputs = placed([0., 0., 0.]);
    inputs.rotation = Some([f32::NAN, 0., 0., 1.]);
    let mut pose = state(1, 0, 0, None);
    let mut context = 0x40;
    assert!(resolve(&mut pose, &inputs, Some(&IDENTITY), &mut context).is_err());
    assert_eq!(pose.cached_matrix, None);
    assert_eq!(pose.cache_valid_raw, 0);
    assert_eq!(pose.pose_flags_raw, 0);
    assert_eq!(context, 0x40);
}

#[test]
fn quaternion_modes_share_raw_coefficients() {
    let raw = [0.1, -0.2, 0.3, 0.9];
    let zero = rotation_matrix(raw, 0).unwrap();
    assert_eq!(rotation_matrix(raw, 8).unwrap(), zero);
    assert_eq!(rotation_matrix(raw, 255).unwrap(), zero);
    assert_eq!(rotation_matrix(QUATERNION_IDENTITY, 0).unwrap(), IDENTITY);
}

#[test]
fn axis_angle_rotates_x_onto_y_about_z() {
    let matrix = rotation_matrix([0., 0., 1., std::f32::consts::FRAC_PI_2], 1).unwrap();
    let expected = [
        0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    for (actual, expected) in matrix.iter().zip(expected) {
        assert!(near(*actual, expected, 1e-6), "{matrix:?}");
    }
}

#[test]
fn euler_modes_are_proper_rotations_and_ignore_fourth_lane() {
    for mode in 2..=7 {
        let matrix = rotation_matrix([0.3, -0.7, 1.1, f32::NAN], mode).unwrap();
        let column = |c: usize| [matrix[c * 4], matrix[c * 4 + 1], matrix[c * 4 + 2]];
        for a in 0..3 {
            for b in 0..3 {
                let dot: f32 = (0..3).map(|i| column(a)[i] * column(b)[i]).sum();
                let expected = if a == b { 1. } else { 0. };
                assert!(near(dot, expected, 1e-5), "mode {mode}: {matrix:?}");
            }
        }
        let [x, y, z] = [column(0), column(1), column(2)];
        let determinant = x[0] * (y[1] * z[2] - y[2] * z[1]) - y[0] * (x[1] * z[2] - x[2] * z[1])
            + z[0] * (x[1] * y[2] - x[2] * y[1]);
        assert!(near(determinant, 1., 1e-5), "mode {mode}");
        assert_eq!(&matrix[12..], &[0., 0., 0., 1.]);
    }
}

#[test]
fn single_axis_euler_x_matches_standard_rotation() {
    let (s, c) = (0.5f32.sin(), 0.5f32.cos());
    let matrix = rotation_matrix([0.5, 0., 0., 0.], 2).unwrap();
    let expected = [1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.];
    for (actual, expected) in matrix.iter().zip(expected) {
        assert!(near(*actual, expected, 1e-6), "{matrix:?}");
    }
}

#[test]
fn sin_cos_tracks_host_reference_and_is_sign_symmetric() {
    let mut angle = -20f32;
    while angle <= 20. {
        let (s, c) = sin_cos(angle).unwrap();
        let reference = f64::from(angle);
        assert!(near(s, reference.sin() as f32, 1e-5), "sin {angle}");
        assert!(near(c, reference.cos() as f32, 1e-5), "cos {angle}");
        let (ns, nc) = sin_cos(-angle).unwrap();
        assert_eq!(ns.to_bits(), (-s).to_bits(), "odd sine at {angle}");
        assert_eq!(nc.to_bits(), c.to_bits(), "even cosine at {angle}");
        angle += 0.0137;
    }
}

#[test]
fn sin_cos_rejects_nonfinite_and_unrepresentable_quadrants() {
    assert!(sin_cos(f32::NAN).is_err());
    assert!(sin_cos(f32::INFINITY).is_err());
    assert!(sin_cos(1e12).is_err());
    assert!(sin_cos(1e6).is_ok());
}
