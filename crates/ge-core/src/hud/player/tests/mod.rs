use super::*;

fn frame(seconds: f32) -> Frame<'static> {
    Frame {
        seconds,
        ..Frame::default()
    }
}

fn close(left: f32, right: f32) {
    assert!((left - right).abs() < 1e-4, "{left} {right}");
}

#[test]
fn the_reticle_opens_as_accuracy_drops() {
    let mut display = Display::default();
    assert_eq!(display.reticle_gap(), None);
    let mut at = |accuracy| {
        display.step(&Frame {
            accuracy: Some(accuracy),
            ..frame(0.)
        });
        display.reticle_gap().unwrap()
    };
    close(at(1.), 0.013);
    close(at(0.), 0.295);
    close(at(7.), 0.013);
}

#[test]
fn a_hit_marker_holds_and_then_fades() {
    let mut display = Display::default();
    assert_eq!(display.hit_opacity(), 0.);
    display.step(&Frame {
        hit_enemy: true,
        ..frame(0.)
    });
    display.step(&frame(0.17));
    close(display.hit_opacity(), 1.);
    display.step(&frame(0.335));
    close(display.hit_opacity(), 0.5);
    display.step(&frame(0.4));
    assert_eq!(display.hit_opacity(), 0.);
}

#[test]
fn a_fifth_damage_mark_waits_for_a_free_place() {
    let mut display = Display::default();
    display.step(&Frame {
        hurt_from: &[0., 1., 2., 3., 4.],
        ..frame(0.)
    });
    display.step(&frame(1.));
    let marks: Vec<_> = display.damage_marks().collect();
    assert_eq!(marks.len(), 4);
    assert!(marks.iter().all(|mark| mark.opacity == 0.5));
    assert_eq!(marks[3].heading, 3.);
    display.step(&Frame {
        hurt_from: &[4.],
        ..frame(1.)
    });
    assert_eq!(display.damage_marks().count(), 1);
}

#[test]
fn messages_keep_the_newest_last_and_fade_in_their_last_second() {
    let mut display = Display::default();
    let kill = |victim| Kill {
        killer: Some(0),
        victim,
    };
    for victim in 1..=5 {
        display.step(&Frame {
            kills: &[kill(victim)],
            ..frame(0.)
        });
    }
    let shown: Vec<_> = display.kills().map(|(kill, _)| kill.victim).collect();
    assert_eq!(shown, [2, 3, 4, 5]);
    display.step(&frame(4.5));
    assert!(display.kills().all(|(_, opacity)| opacity == 0.5));
    display.step(&frame(0.5));
    assert_eq!(display.kills().count(), 0);
}

#[test]
fn the_scoreboard_fades_while_its_button_is_held() {
    let mut display = Display::default();
    let held = Frame {
        scoreboard: true,
        ..frame(0.125)
    };
    display.step(&held);
    assert_eq!(display.scoreboard_opacity(), 0.5);
    display.step(&held);
    display.step(&held);
    assert_eq!(display.scoreboard_opacity(), 1.);
    display.step(&frame(0.25));
    assert_eq!(display.scoreboard_opacity(), 0.);
}

fn enemy(offset: [f32; 3]) -> Frame<'static> {
    Frame {
        enemies: [
            None,
            Some(Contact {
                offset,
                opacity: 1.,
            }),
            None,
            None,
        ],
        ..frame(0.1)
    }
}

#[test]
fn radar_marks_show_the_floor_and_stop_at_the_rim() {
    let blip = |offset| {
        let mut display = Display::default();
        display.step(&enemy(offset));
        display.blips().next()
    };
    let far = blip([0., 3., 40.]).unwrap();
    assert_eq!(
        (far.offset, far.on_rim, far.elevation),
        ([0., RIM], true, Elevation::Above)
    );
    let near = blip([7.4, 0., 0.]).unwrap();
    assert_eq!((near.offset, near.on_rim), ([0.5, 0.], false));
    assert_eq!(blip([1., -3., 0.]).unwrap().elevation, Elevation::Below);
    assert_eq!(blip([1., 2., 0.]).unwrap().elevation, Elevation::Level);
    assert!(blip([0., 0., 171.]).is_none());
}

#[test]
fn a_respawn_clears_the_marks_but_not_the_messages() {
    let mut display = Display::default();
    display.step(&Frame {
        hit_enemy: true,
        hurt_from: &[1.],
        kills: &[Kill {
            killer: None,
            victim: 0,
        }],
        ..enemy([1., 0., 0.])
    });
    display.respawn();
    assert_eq!(display.hit_opacity(), 0.);
    assert_eq!(display.damage_marks().count(), 0);
    assert_eq!(display.blips().count(), 0);
    assert_eq!(display.kills().count(), 1);
}

#[test]
fn the_health_ring_closes_in_as_health_drops() {
    assert_eq!(ring(1.), None);
    let hurt = ring(0.95).unwrap();
    close(hurt.scale, 3.16);
    close(hurt.opacity, 0.4);
    close(ring(0.975).unwrap().opacity, 0.2);
    close(ring(0.43).unwrap().scale, 1.22);
    close(ring(0.).unwrap().scale, 0.7);
    let scales: Vec<_> = (0..100)
        .map(|health| ring(health as f32 / 100.).unwrap().scale)
        .collect();
    assert!(scales.is_sorted());
}

#[test]
fn the_low_health_overlay_starts_below_35() {
    assert_eq!(low_health_opacity(0.35), 0.);
    close(low_health_opacity(0.17), 0.2);
    close(low_health_opacity(0.01), 0.7);
    close(low_health_opacity(0.), 0.7);
}

#[test]
fn a_shot_marks_its_place_for_three_seconds() {
    let mut shot = LastShot::default();
    assert_eq!(shot.mark(), None);
    shot.step(Some([1.; 3]), 0.1);
    shot.step(None, 2.);
    assert_eq!(shot.mark(), Some(([1.; 3], 1.)));
    shot.step(None, 0.5);
    assert_eq!(shot.mark(), Some(([1.; 3], 0.5)));
    shot.step(None, 0.5);
    assert_eq!(shot.mark(), None);
}
