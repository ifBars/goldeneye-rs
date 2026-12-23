use crate::input::{
    AUTO_LEVEL_DELAY, TurnRamp, TurnSettings, auto_level, pointer_turn, response_curve,
};

fn settings() -> TurnSettings {
    TurnSettings {
        fields: [0.4, 0.5, 1.0, 1.0, 0.06, 0.05, 0.75, 0.3, 0.325],
        byte: 4,
    }
}

fn turn(cursor: [f32; 2]) -> [f32; 2] {
    let mut ramp = TurnRamp {
        remaining: 0.0,
        duration: 4.0,
    };
    pointer_turn(cursor, settings(), true, &mut ramp, 1.0 / 60.0)
}

#[test]
fn centre_cursor_and_dead_zone_do_not_turn() {
    assert_eq!(turn([0.5, 0.5]), [0.0, 0.0]);
    assert_eq!(turn([0.69, 0.26]), [0.0, 0.0]);
}

#[test]
fn edges_reach_the_full_rate_with_screen_directions() {
    assert_eq!(turn([1.0, 0.5]), [1.0, 0.0]);
    assert_eq!(turn([0.0, 0.5]), [-1.0, 0.0]);
    // Screen y is down; look y is up.
    assert_eq!(turn([0.5, 0.0]), [0.0, 1.0]);
    assert_eq!(turn([0.5, 1.0]), [0.0, -1.0]);
}

#[test]
fn rate_between_dead_zone_and_edge_follows_the_curve_and_minimum() {
    let [x, _] = turn([0.85, 0.5]);
    let t = (0.7f32 - 0.4) / 0.6;
    assert!((x - (response_curve(t, 4) + 0.06)).abs() < 1e-5);
}

#[test]
fn ramp_scales_the_rate_and_runs_out() {
    let mut ramp = TurnRamp {
        remaining: 4.0,
        duration: 4.0,
    };
    let early = pointer_turn([1.0, 0.5], settings(), true, &mut ramp, 1.0);
    assert!((early[0] - 0.25).abs() < 1e-6);
    let done = pointer_turn([1.0, 0.5], settings(), true, &mut ramp, 10.0);
    assert_eq!((done, ramp.remaining), ([1.0, 0.0], 0.0));
}

#[test]
fn disabled_pointer_writes_zero_and_keeps_the_ramp() {
    let mut ramp = TurnRamp {
        remaining: 2.0,
        duration: 4.0,
    };
    assert_eq!(
        pointer_turn([1.0, 1.0], settings(), false, &mut ramp, 1.0),
        [0.0; 2]
    );
    assert_eq!(ramp.remaining, 2.0);
}

#[test]
fn auto_level_waits_for_movement_after_look_input() {
    assert_eq!(auto_level(0.3, 0.0, 0.5, 0.0, 0.1), (0.3, AUTO_LEVEL_DELAY));
    assert_eq!(
        auto_level(0.3, AUTO_LEVEL_DELAY, 0.0, 0.0, 0.1),
        (0.3, AUTO_LEVEL_DELAY)
    );
    let (pitch, delay) = auto_level(0.3, 0.05, 0.0, 0.5, 0.1);
    assert_eq!((pitch, delay), (0.3, 0.0));
    let (pitch, _) = auto_level(pitch, delay, 0.0, 0.5, 0.1);
    assert!((pitch - 0.225).abs() < 1e-6);
}
