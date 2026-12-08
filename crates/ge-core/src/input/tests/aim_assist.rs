//! Synthetic aim-assist and yaw-rate cases.
use crate::input::*;

const STEP: f32 = 1.0 / 60.0;

fn inputs(target: Option<[f32; 3]>) -> AssistInputs {
    AssistInputs {
        first_gate: true,
        second_gate: true,
        target,
        position: [0.0, 0.0, 0.0],
        yaw: 0.0,
        aiming: true,
        strength: 1.0,
        frame_step: STEP,
    }
}

#[test]
fn approach_lands_on_target_or_steps() {
    assert_eq!(approach(0.0, 1.0, 8.0, 1.0), 1.0);
    assert_eq!(approach(0.0, 1.0, 8.0, 0.0625), 0.5);
    assert_eq!(approach(1.0, 0.0, 8.0, 0.0625), 0.5);
}

#[test]
fn failed_gate_leaves_rate_and_weight_alone() {
    let mut i = inputs(Some([0.0, 0.0, 10.0]));
    i.second_gate = false;
    let r = assist([0.5, 0.25], 0.3, i);
    assert_eq!(r.rate, [0.5, 0.25]);
    assert_eq!(r.assist, 0.0);
    assert_eq!(r.weight, None);
    assert!(!r.in_band);
}

#[test]
fn target_straight_ahead_gives_no_assist_but_raises_weight() {
    let r = assist([0.5, 0.25], 0.0, inputs(Some([0.0, 3.0, 10.0])));
    assert!(r.in_band, "height is ignored");
    assert_eq!(r.assist, 0.0);
    let w = 8.0 * STEP;
    assert_eq!(r.weight, Some(w));
    let scale = 1.0 + w * (AIMED_RATE_FACTOR - 1.0);
    assert_eq!(r.rate, [0.5 * scale, 0.25 * scale]);
}

#[test]
fn out_of_band_target_lowers_weight() {
    let r = assist([1.0, 1.0], 1.0, inputs(Some([0.0, 0.0, 30.0])));
    assert!(!r.in_band);
    assert_eq!(r.weight, Some(1.0 - 8.0 * STEP));
    let near = assist([1.0, 1.0], 1.0, inputs(Some([0.0, 0.0, 5.0])));
    assert!(!near.in_band);
}

#[test]
fn off_axis_target_steers_by_the_distance_limit() {
    // Target at 45 degrees to the right, 10 units away.
    let d = 10.0 / 2f32.sqrt();
    let r = assist([1.0, 1.0], 0.0, inputs(Some([d, 0.0, d])));
    assert!(r.in_band);
    let t = (10.0 - ASSIST_NEAR) / (ASSIST_FAR - ASSIST_NEAR);
    let near = DEGREES_TO_RADIANS * ASSIST_NEAR_DEGREES;
    let far = DEGREES_TO_RADIANS * ASSIST_FAR_DEGREES;
    let limit = (near + t * (far - near)) * (STEP * 1.0);
    let expected = limit / STEP;
    assert!(
        (r.assist - expected).abs() < 1e-4,
        "{} vs {expected}",
        r.assist
    );
    assert!(r.assist > 0.0);

    // Not aiming: in band, no assist, lower factor.
    let mut i = inputs(Some([d, 0.0, d]));
    i.aiming = false;
    let r = assist([1.0, 1.0], 1.0, i);
    assert_eq!(r.assist, 0.0);
    let scale = 1.0 + 1.0 * (UNAIMED_RATE_FACTOR - 1.0);
    assert_eq!(r.rate, [scale, scale]);
}

#[test]
fn assist_is_capped_at_the_remaining_angle() {
    // Tiny angular error: the per-frame limit exceeds it.
    let r = assist([1.0, 1.0], 0.0, inputs(Some([0.001, 0.0, 10.0])));
    let diff = (0.001f64).atan2(10.0) as f32;
    assert!((r.assist - diff / STEP).abs() < 1e-5);
}

#[test]
fn opposing_assist_is_dropped_and_unscaled_rate_used_for_yaw() {
    let d = 10.0 / 2f32.sqrt();
    let i = inputs(Some([d, 0.0, d]));
    let with_input = yaw_step(-1.0, [0.5, 0.5], 0.5, i);
    assert_eq!(with_input.assist.assist, 0.0);
    assert_eq!(with_input.yaw_rate, -0.5, "input times the unscaled rate");
    assert_ne!(
        with_input.pitch_rate,
        [0.5, 0.5],
        "pitch keeps the scaled rate"
    );

    let agreeing = yaw_step(1.0, [0.5, 0.5], 0.5, i);
    assert!(agreeing.assist.assist > 0.0);
    assert_eq!(
        agreeing.yaw_rate,
        1.0 * agreeing.pitch_rate[0] + agreeing.assist.assist
    );
}

#[test]
fn yaw_input_feeds_the_rate_product() {
    let input = yaw_input(0.5, 0.0, LOOK_GAIN, false);
    let step = yaw_step(input, [0.25, 0.5], 0.0, inputs(None));
    // No target: weight decays from zero (stays zero), scale is one.
    assert_eq!(step.yaw_rate, input * 0.25);
}
