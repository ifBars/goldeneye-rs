use super::*;

fn identity() -> [f32; 16] {
    [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ]
}

#[test]
fn nonuniform_scale_is_inverted_and_translation_is_copied() {
    let matrix = [
        2., 0., 0., 0., 0., 4., 0., 0., 0., 0., 8., 0., 10., 20., 30., 1.,
    ];
    let actual = inverse(&matrix).unwrap();
    assert_eq!(
        actual,
        [
            0.5, 0., 0., 0., 0., 0.25, 0., 0., 0., 0., 0.125, 0., 10., 20., 30., 1.
        ]
    );
    let (origin, delta) = working([12., 24., 38., 1.], [2., 4., 8., 0.], &matrix).unwrap();
    assert_eq!(origin, [1., 1., 1., 0.]);
    assert_eq!(delta, [1., 1., 1., 0.]);
}

#[test]
fn shear_inverse_and_current_translation_precede_direction_mapping() {
    // x'=x+2y, y'=y, z'=z; inverse must subtract the shear, not transpose it.
    let matrix = [
        1., 0., 0., 0., 2., 1., 0., 0., 0., 0., 1., 0., 10., 20., 30., 1.,
    ];
    let (origin, delta) = working([17., 23., 34., 99.], [5., 2., 3., 0.], &matrix).unwrap();
    assert_eq!(origin, [1., 3., 4., 0.]);
    assert_eq!(delta, [1., 2., 3., 0.]);
    let mut changed = matrix;
    changed[12] = 15.;
    let (later, _) = working([17., 23., 34., 1.], [0.; 4], &changed).unwrap();
    assert_eq!(later, [-4., 3., 4., 0.]);
}

#[test]
fn homogeneous_row_and_translation_are_preserved_bitwise_and_delta_w_is_used() {
    let matrix = [
        2., 0., 0., 7., 0., 4., 0., 11., 0., 0., 8., 13., 10., 20., 30., 17.,
    ];
    let actual = inverse(&matrix).unwrap();
    for index in [3, 7, 11, 12, 13, 14, 15] {
        assert_eq!(actual[index].to_bits(), matrix[index].to_bits());
    }
    let expected = ([1., 1., 1., 162.], [21., 41., 61., 196.]);
    assert_eq!(
        working([12., 24., 38., -123.], [2., 4., 8., 2.], &matrix).unwrap(),
        expected
    );
    assert_eq!(
        working([12., 24., 38., f32::NAN], [2., 4., 8., 2.], &matrix).unwrap(),
        expected
    );
    let mut signed = identity();
    signed[3] = -0.;
    signed[7] = -0.;
    signed[11] = -0.;
    signed[12] = -0.;
    signed[15] = -0.;
    let actual = inverse(&signed).unwrap();
    for index in [3, 7, 11, 12, 15] {
        assert_eq!(actual[index].to_bits(), (-0f32).to_bits());
    }
}

#[test]
fn exact_singular_inverse_scales_cofactors_by_positive_zero_without_identity_fallback() {
    let matrix = [
        1., 0., 0., 2., 0., 1., 0., 3., 0., 0., 0., 5., 7., 11., 13., 17.,
    ];
    let actual = inverse(&matrix).unwrap();
    assert!(actual[..3].iter().all(|&v| v == 0.));
    assert!(actual[4..7].iter().all(|&v| v == 0.));
    assert!(actual[8..11].iter().all(|&v| v == 0.));
    assert_eq!([actual[3], actual[7], actual[11]], [2., 3., 5.]);
    assert_eq!(&actual[12..], &[7., 11., 13., 17.]);
    assert_eq!(
        working([8., 13., 16., 1.], [1., 2., 3., 0.], &matrix).unwrap(),
        ([0., 0., 0., 23.], [0., 0., 0., 23.])
    );
    let mut negative = matrix;
    negative[0] = -1.;
    assert_eq!(inverse(&negative).unwrap()[10].to_bits(), (-0f32).to_bits());
}

#[test]
fn small_nonzero_determinant_is_not_replaced_with_an_epsilon_fallback() {
    let mut matrix = identity();
    matrix[0] = 0.000001;
    let actual = inverse(&matrix).unwrap();
    assert!((actual[0] - 1_000_000.).abs() < 0.1);
    assert_eq!(actual[5], 1.);
    assert_eq!(actual[10], 1.);
}

// Independent f64 Gauss-Jordan oracle, using row operations rather than cofactors.
fn oracle(matrix: &[f32; 16]) -> [[f64; 3]; 3] {
    let mut rows = [[0.; 6]; 3];
    for (r, row) in rows.iter_mut().enumerate() {
        for (c, value) in row[..3].iter_mut().enumerate() {
            *value = f64::from(matrix[c * 4 + r]);
        }
        row[r + 3] = 1.;
    }
    for pivot in 0..3 {
        let divisor = rows[pivot][pivot];
        assert!(divisor.abs() > 0.01);
        for value in &mut rows[pivot] {
            *value /= divisor;
        }
        let pivot_row = rows[pivot];
        for (index, row) in rows.iter_mut().enumerate() {
            if index == pivot {
                continue;
            }
            let multiple = row[pivot];
            for (value, pivot_value) in row.iter_mut().zip(pivot_row) {
                *value -= multiple * pivot_value;
            }
        }
    }
    std::array::from_fn(|r| std::array::from_fn(|c| rows[r][c + 3]))
}

#[test]
fn authored_nonsingular_matrices_match_independent_f64_inverse_and_line_parameters() {
    for sample in 0..48 {
        let s = sample as f32 / 64.;
        let matrix = [
            2. + s,
            0.25,
            -0.125,
            0.,
            0.5,
            3. + s,
            0.25,
            0.,
            -0.25,
            0.125,
            4. + s,
            0.,
            10. + s,
            20. - s,
            30.,
            1.,
        ];
        let expected = oracle(&matrix);
        let actual = inverse(&matrix).unwrap();
        for (r, row) in expected.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                assert!((f64::from(actual[c * 4 + r]) - value).abs() < 1e-6);
            }
        }
        let origin = [12., 24., 38., 1.];
        let delta = [2., -3., 4., 0.];
        let (local_origin, local_delta) = working(origin, delta, &matrix).unwrap();
        for t in [0., 0.25, 0.5, 1.] {
            for (r, row) in expected.iter().enumerate() {
                let world_relative = std::array::from_fn::<_, 3, _>(|axis| {
                    f64::from(origin[axis]) - f64::from(matrix[12 + axis])
                        + t * f64::from(delta[axis])
                });
                let transformed = row
                    .iter()
                    .zip(world_relative)
                    .map(|(coefficient, coordinate)| coefficient * coordinate)
                    .sum::<f64>();
                let parametric = f64::from(local_origin[r]) + t * f64::from(local_delta[r]);
                assert!((parametric - transformed).abs() < 2e-6);
            }
        }
    }
}

#[test]
fn multiplying_keeps_rounded_x_then_fused_y_z_and_w_order() {
    // Preserve a deliberately cancellation-sensitive full W row: (2^24+1)
    // rounds before -2^24 is fused into that accumulator, yielding zero.
    let mut matrix = identity();
    matrix[3] = 16_777_216.;
    matrix[7] = 1.;
    matrix[11] = -16_777_216.;
    let (origin, delta) = working([1., 1., 1., 5.], [1., 1., 1., 0.], &matrix).unwrap();
    assert_eq!(origin[3], 0.);
    assert_eq!(delta[3], 0.);
    assert_eq!(16_777_216f64 + 1. - 16_777_216., 1.);
}

#[test]
fn cofactor_fused_product_difference_is_not_two_rounded_products() {
    // In the YZ minor, (1+2^-23)*(1-2^-23)-1 has an exact nonzero
    // residual. Rounding the first product separately would erase it.
    let mut matrix = identity();
    matrix[5] = f32::from_bits(0x3f800001);
    matrix[10] = f32::from_bits(0x3f7ffffe);
    matrix[6] = 1.;
    matrix[9] = 1.;
    let actual = inverse(&matrix).unwrap();
    assert_eq!(actual[0], 1.);
    assert_ne!(actual[5], 0.);
    let two_rounded = matrix[5] * matrix[10] - matrix[6] * matrix[9];
    assert_eq!(two_rounded, 0.);
}

#[test]
fn consumed_nonfinite_inputs_and_overflow_are_explicit_host_errors() {
    let mut matrix = identity();
    matrix[0] = f32::NAN;
    assert!(inverse(&matrix).is_err());
    assert!(working([f32::INFINITY, 0., 0., 1.], [0.; 4], &identity()).is_err());
    assert!(working([0.; 4], [0., 0., 0., f32::INFINITY], &identity()).is_err());
    matrix = identity();
    matrix[5] = f32::MAX;
    matrix[10] = f32::MAX;
    assert!(inverse(&matrix).is_err());
    matrix = identity();
    matrix[12] = -f32::MAX;
    assert!(working([f32::MAX, 0., 0., 1.], [0.; 4], &matrix).is_err());
    matrix = identity();
    matrix[3] = f32::MAX;
    assert!(working([2., 0., 0., 1.], [0.; 4], &matrix).is_err());
}
