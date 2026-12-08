use crate::input::*;

fn inputs(axes: [f32; 4]) -> LookInputs {
    LookInputs {
        axes,
        held: Buttons::NONE,
        preset_key: PRESET_KEY_BASE | 0x0b,
        dual_analog: true,
        restricted: false,
        aim_mode: 0,
        layout: LookLayout::SecondStick,
        invert_y: false,
        actor: LookActor::Player { aiming: false },
        stick_cursor: false,
    }
}

fn state() -> LookState {
    LookState {
        look: [0.0; 2],
        cursor: Some([0.5; 2]),
        reset_smoothing: true,
    }
}

fn frame(outcome: LookOutcome) -> LookFrame {
    match outcome {
        LookOutcome::Frame(f) => f,
        LookOutcome::NoActor => panic!("expected a frame"),
    }
}

const T: LookTuning = LookTuning::RETAINED;

#[test]
fn retained_tuning_values() {
    assert_eq!(T.dead_zone, [0.12, 1.0]);
    assert_eq!(T.frame_step, 1.0 / 60.0);
    assert_eq!(T.smoothing_rate, 4.5);
}

#[test]
fn dead_zone_rescales_and_keeps_sign() {
    assert_eq!(dead_zone(0.05, 0.12, 1.0), 0.0);
    assert_eq!(dead_zone(-0.05, 0.12, 1.0), -0.0);
    assert_eq!(dead_zone(2.0, 0.12, 1.0), 1.0);
    assert_eq!(dead_zone(-1.0, 0.12, 1.0), -1.0);
    let mid = dead_zone(0.56, 0.12, 1.0);
    assert!((mid - 0.5).abs() < 1e-6, "{mid}");
    assert_eq!(dead_zone(-0.3, 0.4, 0.4), -0.4);
}

#[test]
fn absent_actor_reports_no_frame() {
    let mut i = inputs([1.0; 4]);
    i.actor = LookActor::Absent;
    assert_eq!(read_look(i, state(), T), LookOutcome::NoActor);
}

#[test]
fn dual_analog_reads_stick_two_with_y_up_and_resets_cursor() {
    // Stored axes are (x, -y): stick 2 pushed fully right and down.
    let f = frame(read_look(inputs([0.0, 0.0, 1.0, 1.0]), state(), T));
    assert_eq!(f.look, [1.0, -1.0]);
    assert_eq!(f.cursor, Some([1.0, -1.0]), "cursor carries the raw look");
    assert_eq!(f.cursor_active, Some(true));
    assert!(!f.cursor_is_position);
    assert_eq!(f.state.cursor, Some([0.5, 0.5]));
    assert!(!f.state.reset_smoothing);
}

#[test]
fn smoothing_blends_toward_the_new_look() {
    let k = smoothing_factor(T);
    let expected_k = 0.5f64.powf(f64::from(10.0 * (T.frame_step * 1.0) * 4.5)) as f32;
    assert_eq!(k, expected_k);
    let mut s = state();
    s.reset_smoothing = false;
    s.look = [0.0, 0.0];
    let f = frame(read_look(inputs([0.0, 0.0, 1.0, 0.0]), s, T));
    assert_eq!(f.look, [1.0 + (0.0 - 1.0) * k, 0.0]);
    assert!(f.look[0] > 0.0 && f.look[0] < 1.0);
}

#[test]
fn reset_request_skips_smoothing_once() {
    let mut s = state();
    s.look = [-1.0, -1.0];
    let f = frame(read_look(inputs([0.0, 0.0, 1.0, -1.0]), s, T));
    assert_eq!(f.look, [1.0, 1.0]);
}

#[test]
fn r_modifier_preset_zeroes_stick_two_while_r_is_held() {
    let mut i = inputs([0.0, 0.0, 1.0, 0.0]);
    i.preset_key = GAMECUBE_R_MODIFIER_PRESET;
    i.held = Buttons::R;
    let f = frame(read_look(i, state(), T));
    assert_eq!(f.look, [0.0, 0.0]);
}

#[test]
fn invert_and_layout_apply_before_the_dead_zone() {
    let mut i = inputs([0.56, -1.0, 0.0, 0.0]);
    i.layout = LookLayout::FirstStick;
    i.invert_y = true;
    let f = frame(read_look(i, state(), T));
    assert!((f.look[0] - 0.5).abs() < 1e-6);
    assert_eq!(f.look[1], -1.0);
}

#[test]
fn non_player_actor_skips_the_dead_zone() {
    let mut i = inputs([0.0, 0.0, 0.05, 0.0]);
    i.actor = LookActor::Other;
    let f = frame(read_look(i, state(), T));
    assert_eq!(f.look[0], 0.05);
}

#[test]
fn stick_cursor_moves_and_clamps_the_cursor() {
    let mut i = inputs([0.0, 0.0, 1.0, -1.0]);
    i.stick_cursor = true;
    let mut s = state();
    s.cursor = Some([0.95, 0.5]);
    let f = frame(read_look(i, s, T));
    // y up input moves the screen cursor up (towards 0).
    assert_eq!(f.cursor, Some([1.0, 0.4]));
    assert!(f.cursor_is_position);
    assert_eq!(f.state.cursor, f.cursor);
    assert_eq!(f.look, [1.0, 1.0], "position cursor skips smoothing");
}

#[test]
fn pointer_mode_leaves_cursor_pending_and_ignores_stick_two() {
    let mut i = inputs([0.0, 0.0, 1.0, 1.0]);
    i.dual_analog = false;
    i.stick_cursor = true;
    let f = frame(read_look(i, state(), T));
    assert_eq!(f.look, [0.0, 0.0]);
    assert_eq!(f.cursor, None);
    assert_eq!(f.cursor_active, None);
    assert_eq!(f.pointer_byte, None);
    assert_eq!(f.state.cursor, None);
}

#[test]
fn pointer_aim_mode_uses_stick_one_and_centres_the_cursor() {
    let mut i = inputs([1.0, 0.0, 0.0, 0.0]);
    i.dual_analog = false;
    i.aim_mode = 2;
    i.actor = LookActor::Player { aiming: true };
    let f = frame(read_look(i, state(), T));
    assert_eq!(f.look, [1.0, 0.0]);
    assert_eq!(f.cursor, Some([0.5, 0.5]));
    assert_eq!(f.cursor_active, Some(false));
    assert_eq!(f.pointer_byte, None);
}

#[test]
fn layout_resolution_by_mode() {
    let base = LayoutInputs {
        restricted: false,
        restricted_row: None,
        dual_analog: true,
        gamecube_channel: false,
        wii_layout: 3,
        gamecube_layout: 1,
        aim_mode: 0,
        actor_layout_locked: None,
    };
    assert_eq!(resolve_look_layout(base), LookLayout::SecondXFirstY);
    let gc = LayoutInputs {
        gamecube_channel: true,
        ..base
    };
    assert_eq!(resolve_look_layout(gc), LookLayout::FirstStick);
    let pointer = LayoutInputs {
        dual_analog: false,
        aim_mode: 2,
        actor_layout_locked: Some(false),
        ..base
    };
    assert_eq!(resolve_look_layout(pointer), LookLayout::FirstXSecondY);
    let locked = LayoutInputs {
        actor_layout_locked: Some(true),
        ..pointer
    };
    assert_eq!(resolve_look_layout(locked), LookLayout::SecondStick);
    let restricted = LayoutInputs {
        restricted: true,
        ..base
    };
    assert_eq!(resolve_look_layout(restricted), LookLayout::SecondStick);
}
