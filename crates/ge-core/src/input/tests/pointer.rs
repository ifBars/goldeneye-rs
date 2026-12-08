//! Synthetic pointer filter cases.
use crate::input::*;

const DT: f32 = f32::from_bits(0x3c88_8889);

fn state() -> PointerState {
    PointerState {
        pointer: [0.25, 0.75],
        previous_pointer: [0.0; 2],
        target: [0.5; 2],
        held: [0.5; 2],
        idle: 0.0,
        gesture_hold: 0.0,
        blend: 0.0,
    }
}

fn inputs(sample: Option<[f32; 2]>) -> PointerInputs {
    PointerInputs {
        sample,
        smoothing: 0.5,
        frame_step: DT,
        time_scale: 1.0,
        auto_centre: AutoCentre::PROFILE_DEFAULT,
        extrapolation: Extrapolation::Unavailable,
    }
}

fn frame(outcome: PointerOutcome) -> PointerFrame {
    match outcome {
        PointerOutcome::Frame(f) => f,
        PointerOutcome::Pending { .. } => panic!("expected a frame"),
    }
}

#[test]
fn valid_sample_is_clamped_smoothed_and_retained() {
    let f = frame(filter_pointer(
        [0.5, 0.5],
        state(),
        inputs(Some([1.5, -0.25])),
    ));
    // clamp -> (1, 0); smoothing 0.5 from the cursor (0.5, 0.5).
    assert_eq!(f.state.pointer, [0.75, 0.25]);
    assert_eq!(f.state.previous_pointer, [0.25, 0.75]);
    assert_eq!(f.state.target, [0.75, 0.25]);
    assert!(f.valid);
    assert!(!f.auto_centred);
    assert_eq!(f.state.idle, 0.0);
    // Return blend starts at 0: blend -> DT / 0.3, weight = blend.
    let blend = DT / RETURN_BLEND_SECONDS;
    assert_eq!(f.state.blend, blend);
    let weight = 1.0 - (1.0 - blend);
    assert_eq!(f.cursor[0], 0.5 + weight * (0.75 - 0.5));
}

#[test]
fn full_blend_follows_the_smoothed_pointer() {
    let mut s = state();
    s.blend = 1.0;
    let f = frame(filter_pointer([0.5, 0.5], s, inputs(Some([0.9, 0.1]))));
    assert_eq!(f.cursor, f.state.pointer);
    assert_eq!(f.state.held, s.held, "return branch does not write held");
}

#[test]
fn lost_pointer_reuses_the_last_pointer_and_counts_idle_time() {
    let mut s = state();
    s.blend = 1.0;
    let f = frame(filter_pointer([0.25, 0.75], s, inputs(None)));
    assert!(!f.valid);
    assert!(!f.auto_centred);
    assert_eq!(f.state.idle, DT);
    assert_eq!(f.state.pointer, s.pointer, "pointer kept when invalid");
    assert_eq!(f.cursor, [0.25, 0.75]);
}

#[test]
fn idle_limit_recentres_with_square_root_ease() {
    let mut s = state();
    s.idle = 0.25 - DT / 2.0;
    s.blend = 1.0;
    s.target = [1.0, 0.0];
    let f = frame(filter_pointer([0.5, 0.5], s, inputs(None)));
    assert!(f.auto_centred);
    assert_eq!(f.state.idle, 0.25, "timer clamps to the limit");
    let blend = 1.0 - DT / RECENTRE_BLEND_SECONDS;
    assert_eq!(f.state.blend, blend);
    let weight = 1.0 - (f64::from(1.0 - blend).powf(0.5) as f32);
    assert_eq!(f.cursor, [0.5 + weight * 0.5, 0.5 + weight * -0.5]);
    assert_eq!(f.state.held, f.cursor);
}

#[test]
fn disabled_auto_centre_keeps_idle_at_zero_and_uses_extrapolation() {
    let mut i = inputs(None);
    i.auto_centre.enabled = false;
    i.extrapolation = Extrapolation::Supplied([0.1, 0.2]);
    let mut s = state();
    s.blend = 1.0;
    let f = frame(filter_pointer([0.5, 0.5], s, i));
    assert_eq!(f.state.idle, 0.0);
    assert_eq!(f.state.target, [0.1, 0.2]);
    // Full weight from the held centre: centre + 1 * (position - centre).
    let blended = |v: f32| 0.5 + 1.0 * (v - 0.5);
    assert_eq!(f.cursor, [blended(0.1), blended(0.2)]);
}

#[test]
fn pending_extrapolation_keeps_partial_timer_writes() {
    let mut i = inputs(None);
    i.auto_centre.enabled = false;
    i.extrapolation = Extrapolation::Pending;
    let mut s = state();
    s.gesture_hold = 0.5;
    match filter_pointer([0.5, 0.5], s, i) {
        PointerOutcome::Pending {
            partial,
            auto_centred,
            valid,
        } => {
            assert_eq!(partial.gesture_hold, 0.5 - DT);
            assert_eq!(partial.idle, 0.0);
            assert_eq!(partial.target, s.target);
            assert!(!auto_centred);
            assert!(!valid);
        }
        PointerOutcome::Frame(_) => panic!("expected pending"),
    }
}

#[test]
fn gesture_hold_counts_down_and_blends_toward_centre() {
    let mut s = state();
    s.gesture_hold = DT / 2.0;
    s.blend = 1.0;
    s.target = [1.0, 1.0];
    let f = frame(filter_pointer([0.5, 0.5], s, inputs(Some([0.5, 0.5]))));
    assert_eq!(f.state.gesture_hold, 0.0, "clamped at zero");
    // Timer reached zero this frame, so the return branch runs.
    assert_eq!(f.state.blend, 1.0);

    let mut s = state();
    s.gesture_hold = 1.0;
    s.blend = 1.0;
    let f = frame(filter_pointer([0.5, 0.5], s, inputs(Some([1.0, 1.0]))));
    let blend = 1.0 - DT / GESTURE_BLEND_SECONDS;
    assert_eq!(f.state.blend, blend);
    // target is the freshly smoothed pointer (0.75, 0.75).
    let weight = 1.0 - (1.0 - blend);
    assert_eq!(f.cursor[0], 0.5 + weight * (0.75 - 0.5));
}

#[test]
fn time_scale_between_zero_and_one_is_divided_back_out() {
    assert_eq!(pointer_frame_step(DT, 1.0), DT);
    let half = pointer_frame_step(DT, 0.5);
    assert_eq!(half, (DT * 0.5) * (1.0 / 0.5));
    assert_eq!(pointer_frame_step(DT, 2.0), DT * 2.0);
    assert_eq!(pointer_frame_step(DT, 0.0), 0.0);
}

#[test]
fn look_reader_runs_the_filter_on_the_pointer_path() {
    let look_inputs = LookInputs {
        axes: [0.0; 4],
        held: Buttons::NONE,
        preset_key: PRESET_KEY_BASE | 0x02,
        dual_analog: false,
        restricted: false,
        aim_mode: 0,
        layout: LookLayout::SecondStick,
        invert_y: false,
        actor: LookActor::Player { aiming: false },
        stick_cursor: true,
    };
    let look_state = LookState {
        look: [0.0; 2],
        cursor: Some([0.5; 2]),
        reset_smoothing: false,
    };
    let mut s = state();
    s.blend = 1.0;
    let stage = PointerStage {
        state: s,
        inputs: inputs(Some([1.0, 0.0])),
    };
    let (outcome, pointer) =
        read_look_with_pointer(look_inputs, look_state, LookTuning::RETAINED, stage);
    let LookOutcome::Frame(look) = outcome else {
        panic!("expected a frame")
    };
    assert_eq!(look.cursor, Some([0.75, 0.25]));
    assert_eq!(look.cursor_active, Some(true));
    assert!(look.cursor_is_position);
    assert_eq!(look.pointer_byte, Some(false));
    assert_eq!(look.state.cursor, Some([0.75, 0.25]));
    assert!(matches!(pointer, Some(PointerOutcome::Frame(_))));

    // Aim mode 2 recentres and deactivates after the filter ran.
    let mut aim = look_inputs;
    aim.aim_mode = 2;
    let (outcome, pointer) = read_look_with_pointer(aim, look_state, LookTuning::RETAINED, stage);
    let LookOutcome::Frame(look) = outcome else {
        panic!("expected a frame")
    };
    assert_eq!(look.cursor, Some([0.5; 2]));
    assert_eq!(look.cursor_active, Some(false));
    assert!(pointer.is_some());

    // Unknown current cursor: the filter is not run.
    let unknown = LookState {
        cursor: None,
        ..look_state
    };
    let (outcome, pointer) =
        read_look_with_pointer(look_inputs, unknown, LookTuning::RETAINED, stage);
    let LookOutcome::Frame(look) = outcome else {
        panic!("expected a frame")
    };
    assert_eq!(look.cursor, None);
    assert_eq!(pointer, None);
}
