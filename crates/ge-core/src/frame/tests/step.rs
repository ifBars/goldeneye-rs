use crate::frame::step::*;

#[test]
fn baseline_rate_matches_initial_seconds_step_and_unit_animation_step() {
    let globals = StepGlobals::from_rate(INITIAL_BASELINES, INITIAL_TIMESCALE, INITIAL_RATE);
    assert_eq!(globals.seconds_step.to_bits(), INITIAL_SECONDS_STEP_BITS);
    assert_eq!(globals.animation_scaled_step, 1.0);
    assert_eq!(globals.primary_scaled_step, 1.0);
    assert_eq!(globals.rate_over_animation, 1.0);
    assert_eq!(globals.rounded_rate, 60);
    assert_eq!(StepGlobals::initial(), globals);
}

#[test]
fn reduced_rate_lengthens_the_step_instead_of_running_extra_updates() {
    let globals = StepGlobals::from_rate(INITIAL_BASELINES, 1.0, 30.0);
    assert_eq!(globals.seconds_step, 1.0f32 / 30.0);
    assert_eq!(globals.animation_scaled_step, 2.0);
    assert_eq!(globals.rounded_rate, 30);
}

#[test]
fn rounded_rate_truncates_rate_plus_half() {
    let globals = StepGlobals::from_rate(INITIAL_BASELINES, 1.0, 44.5);
    assert_eq!(globals.rounded_rate, 45);
    let globals = StepGlobals::from_rate(INITIAL_BASELINES, 1.0, 44.25);
    assert_eq!(globals.rounded_rate, 44);
}

#[test]
fn timescale_setter_recomputes_only_scaled_words() {
    let mut globals = StepGlobals::from_rate(INITIAL_BASELINES, 1.0, 50.0);
    let before = globals;
    globals.set_timescale(0.5);
    assert_eq!(globals.seconds_step, before.seconds_step);
    assert_eq!(globals.rate, before.rate);
    assert_eq!(globals.primary_over_rate, before.primary_over_rate);
    assert_eq!(
        globals.animation_scaled_step,
        before.animation_over_rate * 0.5
    );
    assert_eq!(
        globals.rate_over_primary_unscaled,
        before.rate_over_primary / 0.5
    );
    assert_eq!(globals.scaled_seconds_step(), before.seconds_step * 0.5);
}

#[test]
fn engine_clocks_add_unscaled_and_scaled_steps_separately() {
    let mut globals = StepGlobals::from_rate(INITIAL_BASELINES, 1.0, 60.0);
    globals.set_timescale(2.0);
    let mut clocks = EngineClocks {
        scaled: 3.0,
        app_frames: u32::MAX,
        ..EngineClocks::default()
    };
    clocks.advance(&globals);
    assert_eq!(clocks.unscaled_a, globals.seconds_step);
    assert_eq!(clocks.unscaled_b, globals.seconds_step);
    assert_eq!(clocks.scaled, 3.0 + globals.seconds_step * 2.0);
    assert_eq!(clocks.app_seconds, globals.seconds_step);
    // The source counter is a plain word and wraps.
    assert_eq!(clocks.app_frames, 0);
}
