use super::*;

const FRAME: f32 = 0.1;
const UP: Option<bool> = Some(false);
const DOWN: Option<bool> = Some(true);

/// Runs from `from` with the same buttons and returns when the match leaves.
fn leaves(ending: &mut Ending, held: [Option<bool>; 2], from: f32, to: f32) -> Option<f32> {
    let frames = ((to - from) / FRAME).round() as usize;
    (0..frames)
        .map(|frame| from + frame as f32 * FRAME)
        .find(|&time| ending.step(2, &held, time, FRAME))
}

#[test]
fn it_waits_for_both_players_and_then_a_second() {
    let mut ending = Ending::default();
    assert_eq!(leaves(&mut ending, [UP, UP], 5., 8.), None);
    assert_eq!(ending.choice(0, true, 8.), Choice::Open);
    assert_eq!(leaves(&mut ending, [DOWN, UP], 8., 12.), None);
    assert_eq!(ending.choice(0, true, 12.), Choice::Made);
    let left = leaves(&mut ending, [UP, DOWN], 12., 20.).unwrap();
    assert!((left - 13.).abs() < 0.15, "{left}");
}

#[test]
fn a_button_held_from_the_fight_does_not_count() {
    let mut ending = Ending::default();
    assert_eq!(leaves(&mut ending, [DOWN, DOWN], 0., 20.), None);
    assert_eq!(ending.choice(1, true, 20.), Choice::Open);
    leaves(&mut ending, [UP, UP], 20., 20.2);
    assert!(leaves(&mut ending, [DOWN, DOWN], 20.2, 25.).is_some());
}

#[test]
fn it_leaves_by_itself_after_a_minute() {
    let left = leaves(&mut Ending::default(), [UP, UP], 0., 70.).unwrap();
    assert!((left - 60.).abs() < 0.15, "{left}");
    let left = leaves(&mut Ending::default(), [None, None], 0., 70.).unwrap();
    assert!((left - 60.).abs() < 0.15, "{left}");
}

#[test]
fn a_player_without_controls_does_not_hold_the_other_up() {
    let mut ending = Ending::default();
    leaves(&mut ending, [UP, None], 5., 6.);
    assert!(leaves(&mut ending, [DOWN, None], 6., 8.).is_some());
}

#[test]
fn nothing_shows_before_five_seconds() {
    let ending = Ending::default();
    assert_eq!(ending.choice(0, true, 4.9), Choice::None);
    assert_eq!(ending.choice(0, false, 9.), Choice::None);
}
