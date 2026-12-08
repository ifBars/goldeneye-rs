use crate::input::*;
use std::f32::consts::PI;

fn step(pitch: f32, look_y: f32) -> PitchStep {
    PitchStep {
        pitch,
        look_y,
        rate_y: 0.1,
        gain: LOOK_GAIN,
        actor_scale: 1.0,
        gated: false,
        limits: [-1.0, 1.0],
    }
}

#[test]
fn look_up_lowers_the_stored_pitch() {
    let p = step_pitch(step(0.0, 1.0));
    assert_eq!(p, 7.5 * -0.1);
}

#[test]
fn gate_blocks_look_input() {
    let mut s = step(0.25, 1.0);
    s.gated = true;
    assert_eq!(step_pitch(s), 0.25);
}

#[test]
fn clamp_checks_upper_then_lower() {
    assert_eq!(step_pitch(step(0.9, -1.0)), 1.0);
    assert_eq!(step_pitch(step(-0.9, 1.0)), -1.0);
    // With inverted limits the upper test wins whenever it passes.
    let mut s = step(0.3, 0.0);
    s.limits = [0.5, 0.2];
    assert_eq!(step_pitch(s), 0.2);
    s.pitch = 0.0;
    assert_eq!(step_pitch(s), 0.5);
}

#[test]
fn wrap_only_applies_from_pi() {
    assert_eq!(wrap_pitch(3.0), 3.0);
    let w = wrap_pitch(PI + 0.5);
    assert!((w - (0.5 - PI)).abs() < 1e-5, "{w}");
    let w = wrap_pitch(-(PI + 0.5));
    assert!((w - (PI - 0.5)).abs() < 1e-5, "{w}");
    assert!((wrap_pitch(7.0) - (7.0 - 2.0 * PI)).abs() < 1e-5);
}

#[test]
fn wrap_divisor_is_widened_single_precision() {
    assert_eq!(TWO_PI_F64, f64::from(2.0 * PI));
}

#[test]
fn yaw_input_keeps_actor_bias_when_gated() {
    assert_eq!(yaw_input(1.0, 0.2, LOOK_GAIN, false), 7.5 + 0.2 * 7.5);
    assert_eq!(yaw_input(1.0, 0.2, LOOK_GAIN, true), 0.2 * 7.5);
}

#[test]
fn alternate_rate_scale_values() {
    assert_eq!(ALTERNATE_RATE_SCALE, [0.4125, 0.5225]);
}
