use super::*;
use crate::game::presentation::{AimPoint, CameraSnapshot};

/// A player at `x`, looking along X toward `toward`.
fn view(x: f32, toward: f32) -> PlayerView {
    let camera = CameraSnapshot::developer_probe(&[x, 1.5, 0., toward, 1.5, 0., 55.]).unwrap();
    PlayerView {
        camera,
        aim: Some(AimPoint::Angles([0.; 2])),
        pose: Some(PlayerPose {
            position: [x, 0., 0.],
            yaw: 0.,
        }),
        ..PlayerView::default()
    }
}

fn happened(views: &[PlayerView; 2]) -> Happened<'_> {
    Happened {
        seconds: 0.1,
        views,
        aspects: [2.; 2],
        poses: views.map(|view| view.pose),
        living: [true; 2],
        accuracy: [Some(1.); 2],
        fired: [false; 2],
        radar: versus::Radar::Always,
        scoreboard: [false; 2],
        hits: &[],
        events: &[],
    }
}

fn step<'a>(
    display: &mut MatchDisplay,
    views: &'a [PlayerView; 2],
    change: impl FnOnce(&mut Happened<'a>),
) {
    let mut happened = happened(views);
    change(&mut happened);
    display.step(|_, _, _| Ok(None), &happened).unwrap();
}

#[test]
fn an_enemy_ahead_reddens_the_reticle_and_one_behind_does_not() {
    let mut display = MatchDisplay::default();
    // The first looks at the second, who looks away.
    let views = [view(0., 10.), view(5., 20.)];
    step(&mut display, &views, |_| {});
    assert!(display.display(0).on_enemy());
    assert_eq!(display.display(0).blips().count(), 1);
    assert!(!display.display(1).on_enemy());
    // The radar shows everyone.
    assert_eq!(display.display(1).blips().count(), 1);
    // The dead are neither seen nor aimed at.
    step(&mut display, &views, |happened| {
        happened.living[1] = false;
    });
    assert!(!display.display(0).on_enemy());
    assert_eq!(display.display(0).blips().count(), 0);
    let far = [view(0., 10.), view(26., 40.)];
    step(&mut display, &far, |_| {});
    assert!(!display.display(0).on_enemy());
}

#[test]
fn a_look_through_the_level_is_not_cast_every_frame() {
    let mut display = MatchDisplay::default();
    let views = [view(0., 10.), view(5., 20.)];
    for _ in 0..10 {
        step(&mut display, &views, |happened| happened.seconds = 0.05);
        assert!(display.display(0).on_enemy());
    }
    let looks = display.evidence().looks;
    assert!((4..=6).contains(&looks), "{looks}");
    assert_eq!(display.evidence().look_failures, 0);
}

#[test]
fn a_wall_keeps_the_reticle_white() {
    let views = [view(0., 10.), view(5., 20.)];
    for (wall, red) in [(Some(3.), false), (None, true)] {
        let mut display = MatchDisplay::default();
        let happened = happened(&views);
        display.step(|_, _, _| Ok(wall), &happened).unwrap();
        assert_eq!(display.display(0).on_enemy(), red);
    }
    let mut display = MatchDisplay::default();
    display
        .step(|_, _, _| anyhow::bail!("no level"), &happened(&views))
        .unwrap();
    assert!(!display.display(0).on_enemy());
    assert_eq!(display.evidence().look_failures, 1);
}

#[test]
fn a_hit_marks_both_players_and_a_death_reaches_both_message_lists() {
    let views = [view(0., 10.), view(5., 20.)];
    let hits = [versus::Damage {
        attacker: Some(0),
        victim: 1,
        amount: 1.,
        cause: ge_core::combat::Cause::Bullet { head: false },
    }];
    let events = [versus::Event::Died {
        slot: 1,
        killer: Some(0),
    }];
    // A fall has no direction.
    let fall = [versus::Damage {
        attacker: None,
        victim: 0,
        amount: 0.2,
        cause: ge_core::combat::Cause::Fall,
    }];
    let mut display = MatchDisplay::default();
    step(&mut display, &views, |happened| {
        happened.hits = &hits;
        happened.events = &events;
    });
    assert_eq!(display.display(0).hit_opacity(), 1.);
    assert_eq!(display.display(1).hit_opacity(), 0.);
    let mark = display.display(1).damage_marks().next().unwrap();
    // The attacker stands toward -X.
    assert!((mark.heading + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    assert_eq!(display.display(0).damage_marks().count(), 0);
    for slot in 0..2 {
        assert_eq!(display.display(slot).kills().count(), 1);
    }
    step(&mut display, &views, |happened| happened.hits = &fall);
    assert_eq!(display.display(0).damage_marks().count(), 0);
}

#[test]
fn the_radar_can_wait_for_a_shot_or_stay_empty() {
    let mut display = MatchDisplay::default();
    let views = [view(0., 10.), view(5., 20.)];
    let mut blips = |radar, fired| {
        step(&mut display, &views, |happened| {
            happened.radar = radar;
            happened.fired = [false, fired];
        });
        display.display(0).blips().count()
    };
    assert_eq!(blips(versus::Radar::WhileFiring, false), 0);
    assert_eq!(blips(versus::Radar::WhileFiring, true), 1);
    assert_eq!(blips(versus::Radar::WhileFiring, false), 1);
    assert_eq!(blips(versus::Radar::Off, true), 0);
}
