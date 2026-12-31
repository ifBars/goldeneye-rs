use super::*;
use anyhow::Result;

const DT: f32 = 1. / 60.;

/// Holds the button for `seconds` and returns what happened, with its time.
fn throw(grenades: &mut Grenades, seconds: f32) -> Vec<(f32, Toss)> {
    (0_u16..300)
        .filter_map(|frame| {
            let now = f32::from(frame) * DT;
            let toss = grenades.step(frame == 0, now < seconds, DT)?;
            Some((now, toss))
        })
        .collect()
}

#[test]
fn a_tap_throws_when_the_arm_is_ready_and_the_gun_comes_back() {
    let mut grenades = Grenades::new(2);
    let events = throw(&mut grenades, 0.05);
    let [
        (_, Toss::Started),
        (thrown, Toss::Thrown { fuse }),
        (finished, Toss::Finished),
    ] = events[..]
    else {
        panic!("{events:?}");
    };
    assert!((thrown - 0.6).abs() < 0.03);
    assert!((fuse - 2.7).abs() < 0.03);
    assert!((finished - 0.9).abs() < 0.05);
    assert_eq!((grenades.count(), grenades.busy()), (1, false));
}

#[test]
fn holding_cooks_the_grenade_until_it_bursts_in_the_hand() {
    let events = throw(&mut Grenades::new(1), 2.3);
    assert!(matches!(events[1], (_, Toss::Thrown { fuse }) if (fuse - 1.).abs() < 0.04));
    let events = throw(&mut Grenades::new(1), 9.);
    assert!(matches!(events[1], (at, Toss::Burst) if (at - 3.3).abs() < 0.04));
}

#[test]
fn nothing_is_thrown_without_a_grenade() {
    let mut empty = Grenades::default();
    assert!(throw(&mut empty, 1.).is_empty() && !empty.busy());
}

#[test]
fn a_death_drops_only_a_grenade_without_its_pin() {
    let mut grenades = Grenades::new(2);
    grenades.step(true, true, DT);
    assert_eq!(grenades.drop_live(), None);
    assert_eq!((grenades.count(), grenades.busy()), (2, false));
    grenades.step(true, true, DT);
    grenades.step(false, true, 1.3);
    assert!((grenades.drop_live().unwrap() - 2.).abs() < 1e-4);
    assert_eq!(grenades.count(), 1);
}

/// A level that is only a floor at height 0.
fn floor(from: [f32; 3], direction: [f32; 3], length: f32) -> Result<Option<Contact>> {
    let distance = -from[1] / direction[1];
    Ok(
        (direction[1] < 0. && distance <= length).then_some(Contact {
            distance,
            normal: [0., 1., 0.],
        }),
    )
}

#[test]
fn a_thrown_grenade_bounces_comes_to_rest_and_goes_off() {
    let mut frag = Frag::thrown(0, [0., 1.5, 0.], [0., 0., 1.], None, 2.5);
    let mut frames = 1;
    let mut lowest = f32::MAX;
    while !frag.step(DT, floor).unwrap() {
        frames += 1;
        lowest = lowest.min(frag.position[1]);
        assert!(frames < 200);
    }
    assert!((149..=151).contains(&frames), "{frames}");
    assert!(lowest > 0., "went through the floor: {lowest}");
    assert!(frag.position[1] < 0.2, "still in the air");
    assert!((10. ..20.).contains(&frag.position[2]), "{frag:?}");
}

#[test]
fn a_wall_sends_it_back_slower_whichever_side_the_normal_faces() {
    for normal in [[0., 0., -1.], [0., 0., 1.]] {
        let mut frag = Frag::thrown(0, [0., 1., 0.], [0., 0., 1.], None, 3.);
        let wall = |_, _, _| {
            Ok(Some(Contact {
                distance: 0.2,
                normal,
            }))
        };
        frag.step(DT, wall).unwrap();
        assert!((frag.position[2] - 0.1).abs() < 1e-3);
        frag.step(1., |_, _, _| Ok(None)).unwrap();
        assert!((frag.position[2] - (0.1 - 19. * 0.35)).abs() < 1e-2);
    }
}

#[test]
fn a_near_target_gets_a_softer_throw() {
    let reach = |target| {
        let mut frag = Frag::thrown(0, [0.; 3], [0., 0., 1.], target, 3.);
        frag.step(0.1, |_, _, _| Ok(None)).unwrap();
        frag.position[2]
    };
    assert!((reach(Some(4.)) - 1.).abs() < 1e-4);
    assert!((reach(Some(5.)) - 1.9).abs() < 1e-4);
    assert!((reach(None) - 1.9).abs() < 1e-4);
}

#[test]
fn a_blast_fades_from_three_units_to_six() {
    for (distance, damage) in [(0., 1.5), (3., 1.5), (4., 1.), (6., 0.), (50., 0.)] {
        assert!(
            (blast_damage(distance, FRAG_FULL) - damage).abs() < 1e-6,
            "{distance}"
        );
    }
}
