//! Synthetic move reader cases.
use crate::input::*;

const DT: f32 = f32::from_bits(0x3c88_8889);

fn inputs(axes: [f32; 4]) -> MoveInputs {
    MoveInputs {
        axes,
        held: Buttons::NONE,
        preset_key: PRESET_KEY_BASE | 0x02,
        dual_analog: false,
        restricted: false,
        aim_mode: 0,
        layout: LookLayout::SecondStick,
        player_actor_aiming: Some(false),
        frame_step: DT,
        time_scale: 1.0,
    }
}

#[test]
fn retained_constants() {
    assert_eq!(MOVE_DEAD_ZONE, [0.15, 1.0]);
    assert_eq!(MOVE_SMOOTHING_BASE, 0.25);
}

#[test]
fn layout_zero_moves_with_the_first_stick_y_up() {
    let f = read_move(inputs([0.5, -0.25, 0.9, 0.9]), [0.5, 0.25]);
    // Stored y is negated back; stick 2 is zeroed without dual-analog.
    assert_eq!(f.raw, [0.5, 0.25]);
    // Previous equals new, so smoothing leaves it unchanged.
    assert_eq!(f.smoothed, [0.5, 0.25]);
}

#[test]
fn move_layout_is_the_complement_of_look() {
    let sticks = StickPair {
        first: [1.0, 2.0],
        second: [3.0, 4.0],
    };
    for raw in 0..4u8 {
        let layout = LookLayout::from_raw(raw);
        let look = select_look(layout, sticks);
        let movement = select_move(layout, sticks);
        let mut all = [look[0], look[1], movement[0], movement[1]];
        all.sort_by(f32::total_cmp);
        assert_eq!(all, [1.0, 2.0, 3.0, 4.0], "layout {raw}");
    }
}

#[test]
fn dead_zone_applies_only_on_dual_analog_with_the_player_actor() {
    let mut i = inputs([0.1, 0.0, 0.0, 0.0]);
    i.dual_analog = true;
    assert_eq!(read_move(i, [0.0; 2]).raw, [0.0, 0.0]);
    i.player_actor_aiming = None;
    assert_eq!(read_move(i, [0.0; 2]).raw, [0.1, -0.0]);
    let mut pointer = inputs([0.1, 0.0, 0.0, 0.0]);
    pointer.dual_analog = false;
    assert_eq!(read_move(pointer, [0.0; 2]).raw, [0.1, -0.0]);
}

#[test]
fn pointer_aim_mode_two_while_aiming_stops_movement() {
    let mut i = inputs([1.0, -1.0, 0.0, 0.0]);
    i.aim_mode = 2;
    i.player_actor_aiming = Some(true);
    assert_eq!(read_move(i, [0.0; 2]).raw, [0.0, 0.0]);
    i.restricted = true;
    assert_eq!(read_move(i, [0.0; 2]).raw, [1.0, 1.0]);
}

#[test]
fn r_modifier_preset_zeroes_the_second_stick() {
    let mut i = inputs([0.0, 0.0, 0.8, 0.0]);
    i.dual_analog = true;
    i.layout = LookLayout::FirstStick;
    i.player_actor_aiming = None;
    i.preset_key = GAMECUBE_R_MODIFIER_PRESET;
    assert_eq!(read_move(i, [0.0; 2]).raw, [0.8, -0.0]);
    i.held = Buttons::R;
    assert_eq!(read_move(i, [0.0; 2]).raw, [0.0, 0.0]);
}

#[test]
fn smoothing_uses_quarter_base() {
    let k = move_smoothing_factor(DT, 1.0);
    let expected = 0.25f64.powf(f64::from(10.0 * DT)) as f32;
    assert_eq!(k, expected);
    let f = read_move(inputs([1.0, 0.0, 0.0, 0.0]), [0.0, 0.0]);
    assert_eq!(f.smoothed[0], 1.0 + (0.0 - 1.0) * k);
}
