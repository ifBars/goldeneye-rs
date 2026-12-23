use super::*;
use crate::mission::source_rng::{Budget, SourceRngOwner};

fn close(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn close3(a: Vec3, b: Vec3, tolerance: f32) -> bool {
    (0..3).all(|i| close(a[i], b[i], tolerance))
}

fn level_source(eye: Vec3, target: Vec3) -> PlayerCameraSource {
    PlayerCameraSource {
        view: PlayerViewCache {
            eye,
            target,
            up: [0.0, 1.0, 0.0],
        },
        fov_degrees: 49.0,
        view_override: ViewOverride::Inactive,
        player_new: None,
        render_camera_present: true,
        post_blend_hook: PostBlendHook::NotRequested,
    }
}

fn idle_handler() -> CameraHandler {
    CameraHandler {
        mode: 0,
        eye: [0.0; 3],
        target: [0.0; 3],
        roll: 0.0,
        extra_roll: 0.0,
        shake_amplitude: 0.0,
        fixed_up: false,
        transition: HandlerTransition {
            active: false,
            fov_degrees: 0.0,
            eye: [0.0; 3],
            target: [0.0; 3],
        },
    }
}

#[test]
fn polynomial_trig_tracks_reference_over_several_periods() {
    for step in -400..=400 {
        let x = step as f32 * 0.05;
        assert!(close(fast_sin(x), x.sin(), 2e-6), "sin {x}");
        assert!(close(fast_cos(x), x.cos(), 2e-6), "cos {x}");
        let (s, c) = fast_sincos(x);
        assert!(close(s, x.sin(), 2e-6), "paired sin {x}");
        assert!(close(c, x.cos(), 2e-6), "paired cos {x}");
    }
    assert_eq!(fast_sin(0.0), 0.0);
    assert!(fast_sin(f32::NAN).is_nan());
}

#[test]
fn wrap_reduces_only_at_or_beyond_pi() {
    assert_eq!(wrap_angle(3.0), 3.0);
    assert_eq!(wrap_angle(-3.0), -3.0);
    let pi = std::f32::consts::PI;
    assert!(close(wrap_angle(4.0), 4.0 - 2.0 * pi, 1e-6));
    assert!(close(wrap_angle(-4.0), -4.0 + 2.0 * pi, 1e-6));
    assert!(close(wrap_angle(7.0), 7.0 - 2.0 * pi, 1e-6));
    assert!(close(wrap_angle(-13.0), -13.0 + 4.0 * pi, 1e-5));
    assert!(wrap_angle(f32::NAN).is_nan());
}

#[test]
fn level_view_has_zero_roll_and_source_yaw_pitch() {
    let handler = idle_handler();
    let ahead = evaluate_source(&handler, &level_source([0.0; 3], [0.0, 0.0, 5.0])).unwrap();
    assert_eq!(ahead.roll, 0.0);
    assert!(close(ahead.actor_yaw, 0.0, 1e-7));
    assert!(close(ahead.actor_pitch, 0.0, 1e-6));
    assert_eq!(ahead.render_camera_fov_degrees, Some(49.0));
    assert_eq!(ahead.transition_remaining, None);

    let side = evaluate_source(&handler, &level_source([0.0; 3], [2.0, 0.0, 0.0])).unwrap();
    assert!(close(side.actor_yaw, std::f32::consts::FRAC_PI_2, 1e-6));

    // Looking upward gives a negative pitch: atan2(h, dy) - pi/2.
    let up = evaluate_source(&handler, &level_source([0.0; 3], [0.0, 1.0, 1.0])).unwrap();
    assert!(close(up.actor_pitch, -std::f32::consts::FRAC_PI_4, 1e-6));

    // Straight up clamps the horizontal length to 0.01.
    let vertical = evaluate_source(&handler, &level_source([0.0; 3], [0.0, 3.0, 0.0])).unwrap();
    let expected = (0.01f64.atan2(3.0) as f32) - std::f32::consts::FRAC_PI_2;
    assert!(close(vertical.actor_pitch, expected, 1e-6));
}

#[test]
fn roll_sign_follows_cross_product_against_direction() {
    let handler = idle_handler();
    let tilt = 0.3f32;
    let mut source = level_source([0.0; 3], [0.0, 0.0, 4.0]);
    source.view.up = [tilt.sin(), tilt.cos(), 0.0];
    let right = evaluate_source(&handler, &source).unwrap();
    source.view.up = [-tilt.sin(), tilt.cos(), 0.0];
    let left = evaluate_source(&handler, &source).unwrap();
    assert!(close(right.roll.abs(), tilt, 1e-5));
    assert!(close(right.roll, -left.roll, 1e-6));
    // up x level for an up tilted toward +X points along +Z (the view direction).
    assert!(right.roll > 0.0);
}

#[test]
fn unresolved_branches_do_not_produce_results() {
    let handler = idle_handler();
    let mut source = level_source([0.0; 3], [0.0, 0.0, 1.0]);
    source.view_override = ViewOverride::Active {
        eye: [0.0; 4],
        orientation: [0.0, 0.0, 0.0, 1.0],
    };
    assert_eq!(
        evaluate_source(&handler, &source),
        Err(CameraUnresolved::ViewOverride)
    );
    source.view_override = ViewOverride::Inactive;
    source.post_blend_hook = PostBlendHook::Requested;
    assert_eq!(
        evaluate_source(&handler, &source),
        Err(CameraUnresolved::PostBlendHook)
    );
    source.post_blend_hook = PostBlendHook::NotRequested;
    source.render_camera_present = false;
    let evaluation = evaluate_source(&handler, &source).unwrap();
    assert_eq!(evaluation.render_camera_fov_degrees, None);
}

#[test]
fn transition_blends_eye_target_and_fov_in_source_order() {
    let mut handler = idle_handler();
    handler.transition = HandlerTransition {
        active: true,
        fov_degrees: 70.0,
        eye: [10.0, 0.0, 0.0],
        target: [10.0, 0.0, 10.0],
    };
    let mut source = level_source([0.0; 3], [0.0, 0.0, 10.0]);
    source.player_new = Some(PlayerNewView {
        flag_c7d: true,
        flag_eec: true,
        transition_remaining: 1.5,
        transition_duration: 2.0,
        transition_step: 0.5,
    });
    let blended = evaluate_source(&handler, &source).unwrap();
    assert_eq!(blended.transition_remaining, Some(1.0));
    assert_eq!(blended.eye, [5.0, 0.0, 0.0]);
    assert_eq!(blended.target, [5.0, 0.0, 10.0]);
    assert_eq!(blended.render_camera_fov_degrees, Some(59.5));

    // With +0xc7d clear and +0xeec set, the handler FOV replaces the player
    // FOV before the blend.
    let player = source.player_new.as_mut().unwrap();
    player.flag_c7d = false;
    player.transition_remaining = 0.25;
    player.transition_step = 1.0;
    let replaced = evaluate_source(&handler, &source).unwrap();
    assert_eq!(replaced.transition_remaining, Some(0.0));
    assert_eq!(replaced.render_camera_fov_degrees, Some(70.0));
    assert_eq!(replaced.eye, [0.0; 3]);

    source.player_new.as_mut().unwrap().transition_duration = 0.0;
    source.player_new.as_mut().unwrap().transition_remaining = 1.0;
    source.player_new.as_mut().unwrap().transition_step = 0.0;
    assert!(matches!(
        evaluate_source(&handler, &source),
        Err(CameraUnresolved::NonFinite(_))
    ));
}

#[test]
fn periodic_shake_scales_by_one_shot_amplitude_and_clears_it() {
    let mut handler = idle_handler();
    handler.eye = [0.0, 0.0, 0.0];
    handler.target = [0.0, 0.0, 10.0];
    let mut quiet = handler;
    apply_periodic_shake(&mut quiet, 37);
    assert_eq!(quiet.roll, 0.0);
    assert!(close3(quiet.target, [0.0, 0.0, 10.0], 1e-5));

    handler.shake_amplitude = 2.0;
    let counter = 31u32;
    let mut shaken = handler;
    apply_periodic_shake(&mut shaken, counter);
    let c = counter as f32;
    let wave = fast_sin(0.05 * c);
    assert!(close(shaken.roll, 2.0 * 0.05 * wave, 1e-7));
    assert_eq!(shaken.shake_amplitude, 0.0);
    let lift = 2.0 * 0.0125 * fast_sin(0.5 * c);
    let yaw = 2.0 * 0.1 * wave;
    let expected = [10.0 * yaw.sin(), lift, 10.0 * yaw.cos()];
    assert!(close3(shaken.target, expected, 1e-4), "{:?}", shaken.target);
}

#[test]
fn proximity_jitter_selects_maximum_and_draws_three_values() {
    let mut rng = SourceRngOwner::from_snapshot(0x1234_5678);
    let budget = Budget { draws: 8 };
    let quiet = [None; PROXIMITY_SOURCE_COUNT];
    let untouched =
        apply_proximity_jitter([0.0, 0.0, 5.0], [0.0; 3], &quiet, &mut rng, budget).unwrap();
    assert_eq!(untouched.selected_slot, None);
    assert_eq!(rng.draws_since_snapshot(), 0);

    let mut low = [None; PROXIMITY_SOURCE_COUNT];
    low[2] = Some(0.0005);
    let below = apply_proximity_jitter([0.0, 0.0, 5.0], [0.0; 3], &low, &mut rng, budget).unwrap();
    assert_eq!(below.selected_slot, None);

    let mut sources = [None; PROXIMITY_SOURCE_COUNT];
    sources[1] = Some(0.2);
    sources[4] = Some(0.8);
    sources[7] = Some(0.8);
    let target = [0.0, 0.0, 10.0];
    let jitter = apply_proximity_jitter(target, [0.0; 3], &sources, &mut rng, budget).unwrap();
    assert_eq!(jitter.selected_slot, Some(4));
    assert_eq!(rng.draws_since_snapshot(), 3);
    let bound = 0.8 * 10.0 * (5.0f32).to_radians().tan() + 1e-5;
    for (moved, original) in jitter.target.iter().zip(target) {
        assert!((moved - original).abs() <= bound);
    }

    let mut exhausted = SourceRngOwner::from_snapshot(1);
    assert!(
        apply_proximity_jitter(
            target,
            [0.0; 3],
            &sources,
            &mut exhausted,
            Budget { draws: 2 }
        )
        .is_err()
    );
}

#[test]
fn view_up_rotates_plus_y_about_backward_axis() {
    let eye = [0.0; 3];
    let target = [0.0, 0.0, 1.0];
    assert!(close3(
        build_view_up(eye, target, 0.0, 0.0, false),
        [0.0, 1.0, 0.0],
        1e-6
    ));
    let quarter = std::f32::consts::FRAC_PI_2;
    assert!(close3(
        build_view_up(eye, target, quarter, 0.0, false),
        [1.0, 0.0, 0.0],
        1e-6
    ));
    assert!(close3(
        build_view_up(eye, target, 0.25, 0.25, false),
        build_view_up(eye, target, 0.5, 0.0, false),
        1e-6
    ));
    assert_eq!(
        build_view_up(eye, target, quarter, 0.0, true),
        [0.0, 1.0, 0.0]
    );
}

#[test]
fn projection_uses_source_fov_conversion_and_reflected_look_at() {
    assert!(close(
        sdk_fov_degrees(49.0),
        49.0 * std::f32::consts::PI / 3.1459,
        1e-4
    ));
    let view = CameraView {
        eye: [0.0; 3],
        target: [0.0, 0.0, 1.0],
        up: [0.0, 1.0, 0.0],
        fov_degrees: 49.0,
    };
    let inputs = ProjectionInputs::initial(4.0 / 3.0);
    assert_eq!(inputs.near, 0.02);
    assert_eq!(inputs.far, 13000.0);
    let m = column_major_view_projection(&view, &inputs).unwrap();
    let project = |p: Vec3| -> [f32; 4] {
        std::array::from_fn(|row| {
            (0..4)
                .map(|k| m[k * 4 + row] * [p[0], p[1], p[2], 1.0][k])
                .sum()
        })
    };
    let center = project([0.0, 0.0, 10.0]);
    assert!(center[3] > 0.0 && center[0].abs() < 1e-5 && center[1].abs() < 1e-5);
    let ndc_z = center[2] / center[3];
    assert!((0.0..=1.0).contains(&ndc_z));
    // Source +X lands on screen right when looking along +Z.
    let right = project([1.0, 0.0, 10.0]);
    assert!(right[0] / right[3] > 0.0);
    let above = project([0.0, 1.0, 10.0]);
    assert!(above[1] / above[3] > 0.0);
    let cot = sdk_cotangent(sdk_fov_degrees(49.0));
    assert!(close(above[1] / above[3], cot / 10.0, 1e-5));

    let degenerate = CameraView {
        target: [0.0; 3],
        ..view
    };
    assert!(column_major_view_projection(&degenerate, &inputs).is_err());
    assert!(column_major_view_projection(&view, &ProjectionInputs::initial(0.0)).is_err());
}

#[test]
fn view_bob_offsets_eye_and_target_along_basis() {
    let view = PlayerViewCache {
        eye: [0.0; 3],
        target: [0.0, 0.0, 1.0],
        up: [0.0, 1.0, 0.0],
    };
    let right = [1.0, 0.0, 0.0];
    let up = [0.0, 1.0, 0.0];
    let idle = ViewBob::initial_globals();
    assert_eq!(apply_view_bob(view, right, up, &idle), view);

    let bob = ViewBob {
        scale: 1.0,
        horizontal: 0.5,
        vertical: 0.25,
        gain: 2.0,
        gain_scale: 1.0,
        phase: 0.125,
        ..idle
    };
    let moved = apply_view_bob(view, right, up, &bob);
    let sway = 0.5 * fast_sin(std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * 0.125) * 2.0;
    let lift = 0.25 * fast_sin(4.0 * std::f32::consts::PI * 0.125) * 2.0;
    assert!(close3(moved.eye, [sway, lift, 0.0], 1e-6));
    assert!(close3(moved.target, [sway, lift, 1.0], 1e-6));

    let disabled = ViewBob {
        enabled: false,
        dip_active: true,
        dip_phase: 1.0,
        ..bob
    };
    let dipped = apply_view_bob(view, right, up, &disabled);
    assert!(close3(dipped.eye, [0.0, 0.1, 0.0], 1e-6));
}

#[test]
fn frame_runs_in_source_order_and_keeps_unknowns_explicit() {
    let handler = idle_handler();
    let source = level_source([1.0, 2.0, 3.0], [1.0, 2.0, 13.0]);
    let mut rng = SourceRngOwner::from_snapshot(7);
    let frame = update_camera_frame(
        &handler,
        CameraFrameInputs {
            source: Some(&source),
            frame_counter: 0,
            previous_view_eye: [1.0, 2.0, 3.0],
            proximity_intensities: [None; PROXIMITY_SOURCE_COUNT],
            rng: &mut rng,
            rng_budget: Budget { draws: 3 },
            previous_fov_degrees: None,
        },
    )
    .unwrap();
    assert_eq!(frame.view.eye, [1.0, 2.0, 3.0]);
    assert!(close3(frame.view.target, [1.0, 2.0, 13.0], 1e-5));
    assert!(close3(frame.view.up, [0.0, 1.0, 0.0], 1e-6));
    assert_eq!(frame.view.fov_degrees, 49.0);
    assert_eq!(frame.handler.shake_amplitude, 0.0);

    let mut mode10 = handler;
    mode10.mode = 10;
    let mut rng = SourceRngOwner::from_snapshot(7);
    let result = update_camera_frame(
        &mode10,
        CameraFrameInputs {
            source: Some(&source),
            frame_counter: 0,
            previous_view_eye: [0.0; 3],
            proximity_intensities: [None; PROXIMITY_SOURCE_COUNT],
            rng: &mut rng,
            rng_budget: Budget { draws: 3 },
            previous_fov_degrees: None,
        },
    );
    assert_eq!(result, Err(CameraUnresolved::HandlerMode10));

    let mut rng = SourceRngOwner::from_snapshot(7);
    let no_source = update_camera_frame(
        &handler,
        CameraFrameInputs {
            source: None,
            frame_counter: 0,
            previous_view_eye: [0.0; 3],
            proximity_intensities: [None; PROXIMITY_SOURCE_COUNT],
            rng: &mut rng,
            rng_budget: Budget { draws: 3 },
            previous_fov_degrees: None,
        },
    );
    assert_eq!(no_source, Err(CameraUnresolved::MissingRenderCamera));
}

#[test]
fn view_configuration_scales_half_the_height_by_the_half_angle() {
    let view = super::configure_view([0.0, 0.0, 640.0, 400.0], std::f32::consts::FRAC_PI_2);
    assert_eq!(view.rect, [0.0, 0.0, 640.0, 400.0]);
    assert!((view.focal - 200.0).abs() < 1.0e-3);
    // A zero tangent leaves the focal length zero instead of infinite.
    assert_eq!(
        super::configure_view([0.0, 0.0, 1.0, 400.0], 0.0).focal,
        0.0
    );
}
