use super::*;
use crate::gameplay_input::aim::Raised;
use ge_core::input::{ProfileControlFloats, turn_rate};

const DT: f32 = 1. / 60.;

fn aim(aiming: bool, enemy: Option<[f32; 3]>) -> AimInput {
    AimInput {
        sights: Raised { aiming, zoom: 1. },
        enemy,
        ..Default::default()
    }
}

fn stick(look: f32, push: f32, aim: &AimInput) -> Stick {
    let settings = ProfileControlFloats::PROFILE_DEFAULT.unaimed(true, 4);
    Stick {
        look: [look, 0.],
        rates: turn_rate(with_speeds(settings, aim), false, 0),
        push,
        position: [0.; 3],
        yaw: 0.,
    }
}

/// Degrees per second after the slowdown has had time to fade in.
fn settled(look: f32, push: f32, aim: AimInput) -> (StickTurn, f32) {
    let mut state = StickAim::default();
    let stick = stick(look, push, &aim);
    for _ in 0..30 {
        state.turn(&stick, &aim, DT);
    }
    let turn = state.turn(&stick, &aim, DT);
    (turn, turn.yaw_velocity.to_degrees())
}

#[test]
fn default_speeds_are_the_originals() {
    let (hip, yaw) = settled(1., 0., aim(false, None));
    assert!((yaw - 133.).abs() < 1., "{yaw}");
    let pitch = (hip.pitch_rate * LOOK_GAIN).to_degrees();
    assert!((pitch - 67.).abs() < 1., "{pitch}");
    let (aimed, yaw) = settled(1., 0., aim(true, None));
    assert!((yaw - 93.).abs() < 1., "{yaw}");
    let pitch = (aimed.pitch_rate * LOOK_GAIN).to_degrees();
    assert!((pitch - 45.).abs() < 1., "{pitch}");
}

#[test]
fn an_enemy_in_range_slows_turning() {
    let near = Some([0., 0., 10.]);
    for (aiming, share) in [(false, 0.4), (true, 0.65)] {
        let (_, free) = settled(1., 0., aim(aiming, None));
        let (turn, slowed) = settled(1., 0., aim(aiming, near));
        assert!(turn.slowed && !turn.pulled);
        assert!((slowed / free - share).abs() < 1e-3);
        for outside in [4., 30.] {
            let (_, yaw) = settled(1., 0., aim(aiming, Some([0., 0., outside])));
            assert_eq!(yaw, free);
        }
    }
}

#[test]
fn the_view_is_pulled_only_while_aiming_and_moving() {
    let enemy = Some([0.5, 0., 5.5]);
    let (turn, yaw) = settled(0., 1., aim(true, enemy));
    assert!(turn.pulled);
    assert!((yaw - 20.).abs() < 0.1, "{yaw}");
    let (_, half) = settled(0., 0.5, aim(true, enemy));
    assert!((half - 10.).abs() < 0.1, "{half}");
    assert_eq!(settled(0., 0., aim(true, enemy)).1, 0.);
    assert_eq!(settled(0., 1., aim(false, enemy)).1, 0.);
}

#[test]
fn turning_away_from_the_enemy_is_free() {
    let enemy = Some([0.5, 0., 5.5]);
    let (turn, yaw) = settled(-1., 1., aim(true, enemy));
    assert!(!turn.pulled);
    assert_eq!(yaw, settled(-1., 1., aim(true, None)).1);
}

#[test]
fn the_switch_turns_assist_off() {
    let mut off = aim(true, Some([0.5, 0., 5.5]));
    off.stick.assist = false;
    let (turn, yaw) = settled(1., 1., off);
    assert!(!turn.slowed && !turn.pulled);
    assert_eq!(yaw, settled(1., 1., aim(true, None)).1);
}

#[test]
fn a_scope_slows_the_aimed_speeds() {
    let mut scoped = aim(true, None);
    scoped.sights.zoom = 0.35;
    let ratio = settled(1., 0., scoped).1 / settled(1., 0., aim(true, None)).1;
    assert!((ratio - 0.5).abs() < 1e-3);
}
