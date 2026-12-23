use super::*;

fn close(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

/// Independent f64 reference for Ry·Rx·Rz, column-major.
fn reference_matrix(e: [f64; 3]) -> [f64; 16] {
    let (sx, cx) = e[0].sin_cos();
    let (sy, cy) = e[1].sin_cos();
    let (sz, cz) = e[2].sin_cos();
    [
        cy * cz + sy * sx * sz,
        cx * sz,
        cy * sx * sz - sy * cz,
        0.,
        sy * sx * cz - cy * sz,
        cx * cz,
        cy * sx * cz + sy * sz,
        0.,
        sy * cx,
        -sx,
        cy * cx,
        0.,
        0.,
        0.,
        0.,
        1.,
    ]
}

const ANGLES: [[f32; 3]; 6] = [
    [0., 0., 0.],
    [0.3, -1.2, 2.5],
    [-1.4, 3.0, -0.7],
    [1.0, 0.25, 0.0],
    [-0.01, 6.0, -6.2],
    [1.5, -2.9, 0.4],
];

/// Independent f64 reference for Rx·Rz·Ry, column-major.
fn reference_order3(e: [f64; 3]) -> [f64; 16] {
    let (sx, cx) = e[0].sin_cos();
    let (sy, cy) = e[1].sin_cos();
    let (sz, cz) = e[2].sin_cos();
    [
        cz * cy,
        cx * sz * cy + sx * sy,
        sx * sz * cy - cx * sy,
        0.,
        -sz,
        cx * cz,
        sx * cz,
        0.,
        cz * sy,
        cx * sz * sy - sx * cy,
        sx * sz * sy + cx * cy,
        0.,
        0.,
        0.,
        0.,
        1.,
    ]
}

#[test]
fn order_three_matrix_is_x_then_z_then_y() {
    for angles in ANGLES {
        let [x, y, z] = angles;
        let matrix = euler_order3_matrix([x, y, z, 9.0]).unwrap();
        let reference = reference_order3(angles.map(f64::from));
        for (lane, (value, expected)) in matrix.iter().zip(reference).enumerate() {
            assert!(
                close(*value, expected as f32, 4e-6),
                "{angles:?} lane {lane}: {value} != {expected}"
            );
        }
    }
    assert!(euler_order3_matrix([f32::NAN, 0.0, 0.0, 0.0]).is_err());
}

#[test]
fn sin_cos_tracks_host_trig_and_rejects_unsupported() {
    for step in -400..=400 {
        let angle = step as f32 * 0.037;
        let (s, c) = sin_cos(angle).unwrap();
        assert!(close(s, angle.sin(), 2e-6), "sin {angle}");
        assert!(close(c, angle.cos(), 2e-6), "cos {angle}");
    }
    let (s, _) = sin_cos(-0.0).unwrap();
    assert_eq!(
        s.to_bits(),
        0.0f32.to_bits(),
        "negative zero counts as nonnegative"
    );
    assert!(sin_cos(f32::NAN).is_err());
    assert!(sin_cos(f32::INFINITY).is_err());
    assert!(sin_cos(1.0e8).is_err());
}

#[test]
fn order_four_matrix_is_y_then_x_then_z() {
    for e in ANGLES {
        let m = euler_order4_matrix([e[0], e[1], e[2], 9.0]).unwrap();
        let r = reference_matrix(e.map(f64::from));
        for i in 0..16 {
            assert!(
                close(m[i], r[i] as f32, 4e-6),
                "{e:?} lane {i}: {} {}",
                m[i],
                r[i]
            );
        }
    }
    let m = euler_order4_matrix([0.; 4]).unwrap();
    assert_eq!(
        m[9].to_bits(),
        (-0.0f32).to_bits(),
        "1.0 * -sin(0) keeps its sign"
    );
    assert_eq!(&m[12..], &[0., 0., 0., 1.]);
}

#[test]
fn order_four_quaternion_matches_matrix() {
    for e in ANGLES {
        let euler = [e[0], e[1], e[2], 0.];
        let q = euler_order4_quaternion(euler).unwrap();
        let from_q = quaternion_matrix_8036da60(q);
        let m = euler_order4_matrix(euler).unwrap();
        for i in 0..12 {
            assert!(close(from_q[i], m[i], 1e-5), "{e:?} lane {i}");
        }
    }
}

#[test]
fn quaternion_euler_round_trips_inside_pitch_range() {
    for e in [
        [0.3f32, -1.2, 2.5],
        [-1.4, 3.0, -0.7],
        [1.0, 0.25, 0.0],
        [0., 0., 0.],
    ] {
        let q = euler_order4_quaternion([e[0], e[1], e[2], 0.]).unwrap();
        let back = quaternion_euler_order4(q);
        for i in 0..3 {
            assert!(close(back[i], e[i], 2e-5), "{e:?} lane {i}: {back:?}");
        }
        assert_eq!(back[3], 0.);
    }
}

#[test]
fn matrix_euler_gimbal_branches() {
    let mut m = [0.0f32; 16];
    m[0] = 0.6;
    m[4] = -0.8;
    m[9] = 1.0;
    let e = matrix_euler_order4(&m);
    assert_eq!(e[0], -HALF_PI);
    assert!(close(e[1], (0.8f32).atan2(0.6), 1e-7));
    assert_eq!(e[2], 0.);
    m[9] = -1.5;
    let e = matrix_euler_order4(&m);
    assert_eq!(e[0], HALF_PI);
    assert!(close(e[1], (-0.8f32).atan2(0.6), 1e-7));
    m[9] = f32::NAN;
    assert_eq!(
        matrix_euler_order4(&m)[0],
        -HALF_PI,
        "NaN pivot is not less than one"
    );
}

#[test]
fn interpolation_linear_path_and_sign() {
    let identity = [0., 0., 0., 1.];
    assert_eq!(interpolate(identity, identity, 0.25), identity);
    // Opposite-sign duplicate: |dot| = 1, linear weights, from weight negated.
    assert_eq!(
        interpolate(identity, [0., 0., 0., -1.], 0.25),
        [0., 0., 0., -1.]
    );
}

#[test]
fn interpolation_follows_the_arc() {
    let half = std::f32::consts::FRAC_PI_4;
    let identity = [0., 0., 0., 1.];
    let quarter = [0., half.sin(), 0., half.cos()];
    for (t, expected) in [(0.0f32, 0.0f32), (0.5, 0.25), (1.0, 0.5), (0.3, 0.15)] {
        let q = interpolate(identity, quarter, t);
        let angle = expected * std::f32::consts::FRAC_PI_2;
        assert!(close(q[1], angle.sin(), 3e-5), "t {t}: {q:?}");
        assert!(close(q[3], angle.cos(), 3e-5), "t {t}: {q:?}");
        assert_eq!(q[0], 0.);
    }
    // Negative hemisphere target takes the shorter arc through the from sign.
    let flipped = quarter.map(|v| -v);
    let q = interpolate(identity, flipped, 0.5);
    assert!(close(
        q[1],
        -(0.25f32 * std::f32::consts::FRAC_PI_2).sin(),
        3e-5
    ));
    assert!(close(
        q[3],
        -(0.25f32 * std::f32::consts::FRAC_PI_2).cos(),
        3e-5
    ));
}
