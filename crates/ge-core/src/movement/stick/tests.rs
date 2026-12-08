use super::*;

fn command(movement: [f32; 2]) -> Command {
    Command {
        raw: [0.0, 1.0],
        movement,
        aim: [0.25, -0.5],
        look: [1.0, 0.0],
        word28: 0.0,
        step: 1.0 / 60.0,
        flags: [0; 3],
        buttons: [0; 2],
        word3c: 0,
    }
}

const PLAIN: Context = Context {
    look_layout: 0,
    zero_sticks: false,
};

#[test]
fn movement_pair_maps_to_forward_angle_and_full_magnitude() {
    let out = intake(&command([0.0, 1.0]), PLAIN).unwrap();
    assert_eq!(
        out.movement_polar,
        Polar {
            angle: 0.0,
            magnitude: 1.0
        }
    );
    // Pair D is (1, 0): a quarter turn toward +x.
    assert_eq!(out.look_polar.angle, std::f32::consts::FRAC_PI_2);
    assert_eq!(out.aim, [0.25, -0.5]);
}

#[test]
fn dead_zone_and_linear_remap() {
    assert_eq!(polar([0.0, 0.25], FULL).magnitude, 0.0);
    assert_eq!(polar([0.0, 0.0], FULL).magnitude, 0.0);
    // (0.625 − 0.25) / 0.75 = 0.5.
    assert_eq!(polar([0.0, 0.625], FULL).magnitude, 0.5);
    assert_eq!(polar([0.6, 0.8], FULL).magnitude, 1.0);
}

#[test]
fn look_layout_two_or_three_lowers_move_threshold_only() {
    let layout = Context {
        look_layout: 3,
        zero_sticks: false,
    };
    let c = Command {
        look: [0.0, 0.7],
        ..command([0.0, 0.7])
    };
    let out = intake(&c, layout).unwrap();
    assert_eq!(out.movement_polar.magnitude, 1.0);
    assert!(out.look_polar.magnitude < 1.0);
    let out = intake(&c, PLAIN).unwrap();
    assert!(out.movement_polar.magnitude < 1.0);
}

#[test]
fn zeroing_flag_clears_every_pair_before_polar() {
    let out = intake(
        &command([0.0, 1.0]),
        Context {
            look_layout: 0,
            zero_sticks: true,
        },
    )
    .unwrap();
    assert_eq!(out.movement, [0.0; 2]);
    assert_eq!(out.aim, [0.0; 2]);
    assert_eq!(out.movement_polar.magnitude, 0.0);
}

#[test]
fn nonfinite_input_is_rejected() {
    assert!(intake(&command([f32::NAN, 0.0]), PLAIN).is_err());
}
