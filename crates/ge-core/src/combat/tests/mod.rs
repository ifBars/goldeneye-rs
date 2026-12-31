mod pickup;

use super::*;

const DT: f32 = 1. / 60.;
const PULL: Controls = Controls {
    fire_pressed: true,
    fire_held: true,
    reload_pressed: false,
};
const HOLD: Controls = Controls {
    fire_pressed: false,
    ..PULL
};
const RELOAD: Controls = Controls {
    fire_pressed: false,
    fire_held: false,
    reload_pressed: true,
};

fn spec() -> WeaponSpec {
    WeaponSpec {
        damage: Falloff::flat(0.5),
        mission_damage: Falloff::flat(0.5),
        magazine: 2,
        reserve: 3,
        pellets: Pellets::ONE,
        flight: None,
        shot_interval: 0.1,
        handling: Handling {
            load: 0.3,
            reload: 0.5,
            lower: 0.1,
            raise: 0.1,
            shells: None,
        },
        range: 50.,
        mode: FireMode::Semi,
        aimed_view: 30.,
        hip: STAND_IN_STEADINESS,
        aimed: STAND_IN_STEADINESS,
        crouched_accuracy: 1.,
    }
}

fn idle(weapon: &mut Weapon, seconds: f32) -> usize {
    (0..(seconds / DT).ceil() as usize)
        .filter(|_| weapon.step(Controls::default(), DT).reload_finished)
        .count()
}

#[test]
fn a_semi_automatic_weapon_fires_once_per_pull() {
    let mut weapon = Weapon::new(spec()).unwrap();
    assert!(weapon.step(PULL, DT).fired);
    assert!((0..60).all(|_| !weapon.step(HOLD, DT).fired));
    assert_eq!(
        weapon.ammo(),
        Ammo {
            magazine: 1,
            reserve: 3
        }
    );
}

#[test]
fn an_automatic_weapon_keeps_its_rate_at_any_frame_rate() {
    for rate in [10_u8, 15, 11] {
        for frames in [60_u8, 144, 50] {
            let mut weapon = Weapon::new(WeaponSpec {
                mode: FireMode::Automatic,
                magazine: 100,
                shot_interval: 1. / f32::from(rate),
                ..spec()
            })
            .unwrap();
            let shots = (0..2 * u32::from(frames))
                .filter(|_| weapon.step(HOLD, 1. / f32::from(frames)).fired)
                .count();
            let expected = 2 * usize::from(rate);
            assert!(
                (expected..=expected + 1).contains(&shots),
                "{shots} shots at {rate} a second and {frames} frames"
            );
        }
    }
}

#[test]
fn a_burst_finishes_by_itself_and_stops_with_the_magazine() {
    let fired = |magazine| {
        let mut weapon = Weapon::new(WeaponSpec {
            mode: FireMode::Burst(3),
            magazine,
            ..spec()
        })
        .unwrap();
        assert!(weapon.step(PULL, DT).fired);
        let rest = (0..60)
            .map(|_| weapon.step(Controls::default(), DT))
            .inspect(|events| assert!(!events.dry))
            .filter(|events| events.fired)
            .count();
        1 + rest
    };
    assert_eq!((fired(10), fired(2)), (3, 2));
}

#[test]
fn a_pull_inside_the_interval_is_ignored_without_reloading() {
    let mut weapon = Weapon::new(spec()).unwrap();
    assert!(weapon.step(PULL, DT).fired);
    assert_eq!(weapon.step(PULL, DT), StepEvents::default());
}

#[test]
fn an_empty_magazine_reloads_and_then_runs_dry() {
    let mut weapon = Weapon::new(spec()).unwrap();
    assert!(weapon.step(PULL, DT).fired);
    idle(&mut weapon, 0.2);
    assert!(weapon.step(PULL, DT).fired);
    // By itself, once the last shot is over.
    let waited = (0..60)
        .take_while(|_| !weapon.step(Controls::default(), DT).reload_started)
        .count();
    assert!((1..20).contains(&waited), "{waited}");
    assert!(weapon.reloading());
    assert!(!weapon.step(PULL, DT).fired, "a reload blocks the trigger");
    assert_eq!(idle(&mut weapon, 0.6), 1);
    assert_eq!(
        weapon.ammo(),
        Ammo {
            magazine: 2,
            reserve: 1
        }
    );
    // A partial reload moves only what is left.
    assert!(weapon.step(PULL, DT).fired);
    assert!(weapon.step(RELOAD, DT).reload_started);
    idle(&mut weapon, 0.6);
    let left = weapon.ammo();
    assert_eq!((left.magazine, left.reserve), (2, 0));
    assert!(weapon.step(PULL, DT).fired);
    idle(&mut weapon, 0.2);
    assert_eq!(
        weapon.ammo(),
        Ammo {
            magazine: 1,
            reserve: 0
        }
    );
    assert!(weapon.step(PULL, DT).fired);
    idle(&mut weapon, 0.2);
    assert!(weapon.step(PULL, DT).dry);
}

#[test]
fn a_full_magazine_does_not_reload() {
    let mut weapon = Weapon::new(spec()).unwrap();
    assert_eq!(weapon.step(RELOAD, DT), StepEvents::default());
}

#[test]
fn unusable_numbers_are_rejected() {
    assert!(Weapon::new(STAND_IN_PISTOL).is_ok());
    for bad in [
        WeaponSpec {
            magazine: 0,
            ..spec()
        },
        WeaponSpec {
            range: f32::NAN,
            ..spec()
        },
        WeaponSpec {
            mode: FireMode::Burst(0),
            ..spec()
        },
        WeaponSpec {
            aimed_view: 0.,
            ..spec()
        },
        WeaponSpec {
            handling: Handling {
                raise: -1.,
                ..spec().handling
            },
            ..spec()
        },
    ] {
        assert!(Weapon::new(bad).is_err());
    }
}

fn body(feet: [f32; 3]) -> Body {
    Body {
        feet,
        ..STAND_IN_BODY
    }
}

fn shot(origin: [f32; 3], direction: [f32; 3]) -> Shot {
    let length = direction.iter().map(|v| v * v).sum::<f32>().sqrt();
    Shot {
        shooter: 0,
        origin,
        direction: direction.map(|v| v / length),
        range: 50.,
        damage: Falloff::flat(0.25),
    }
}

const EYE: [f32; 3] = [0., 1.2, 0.];

#[test]
fn a_shot_hits_the_other_player_and_never_the_shooter() {
    let bodies = [(0, body([0.; 3])), (1, body([0., 0., 10.]))];
    let ShotEnd::Player(hit) = resolve_shot(&shot(EYE, [0., 0., 1.]), None, &bodies) else {
        panic!("missed");
    };
    assert_eq!((hit.shooter, hit.target, hit.damage), (0, 1, 0.25));
    assert!((hit.distance - 9.65).abs() < 0.02, "{hit:?}");
    assert_eq!(
        resolve_shot(&shot(EYE, [0., 0., -1.]), None, &bodies),
        ShotEnd::Miss
    );
}

#[test]
fn a_wall_in_front_stops_the_shot_and_one_behind_does_not() {
    let bodies = [(1, body([0., 0., 10.]))];
    let forward = shot(EYE, [0., 0., 1.]);
    assert!(matches!(
        resolve_shot(&forward, Some(5.), &bodies),
        ShotEnd::World { distance: 5., .. }
    ));
    assert!(matches!(
        resolve_shot(&forward, Some(12.), &bodies),
        ShotEnd::Player(_)
    ));
}

#[test]
fn the_capsule_has_rounded_ends_and_a_top() {
    let bodies = [(1, body([0., 0., 10.]))];
    let hits = |origin, direction| {
        matches!(
            resolve_shot(&shot(origin, direction), None, &bodies),
            ShotEnd::Player(_)
        )
    };
    assert!(hits([0., 1.7, 0.], [0., 0., 1.]));
    assert!(!hits([0., 1.8, 0.], [0., 0., 1.]), "over the head");
    assert!(
        !hits([0.33, 1.7, 0.], [0., 0., 1.]),
        "past the rounded head"
    );
    assert!(hits([0.33, 1., 0.], [0., 0., 1.]));
    assert!(!hits([0.36, 1., 0.], [0., 0., 1.]), "past the side");
    assert!(hits([0., 20., 10.], [0., -1., 0.]), "from straight above");
    assert!(hits([0., 1., 10.], [0., 0., 1.]), "from inside");
}

#[test]
fn a_crouched_player_is_under_a_level_shot() {
    let level = shot([0., 1.5, 0.], [0., 0., 1.]);
    let hit = |crouch| {
        let bodies = [(1, Body::player([0., 0., 10.], crouch))];
        matches!(resolve_shot(&level, None, &bodies), ShotEnd::Player(_))
    };
    assert!(hit(0.) && !hit(1.));
}

#[test]
fn the_nearest_player_in_range_is_hit() {
    let forward = shot(EYE, [0., 0., 1.]);
    let bodies = [
        (2, body([0., 0., 20.])),
        (1, body([0., 0., 10.])),
        (3, body([0., 0., 60.])),
    ];
    assert!(matches!(
        resolve_shot(&forward, None, &bodies),
        ShotEnd::Player(Hit { target: 1, .. })
    ));
    assert_eq!(resolve_shot(&forward, None, &bodies[2..]), ShotEnd::Miss);
}

#[test]
fn the_head_takes_more_and_the_legs_less() {
    let bodies = [(1, body([0., 0., 10.]))];
    let at = |height| {
        let level = shot([0., height, 0.], [0., 0., 1.]);
        let ShotEnd::Player(hit) = resolve_shot(&level, None, &bodies) else {
            panic!("missed at {height}");
        };
        (hit.damage, hit.part)
    };
    assert_eq!(at(1.6), (0.25 * HEAD_DAMAGE, Part::Head));
    assert_eq!(at(1.), (0.25, Part::Torso));
    assert_eq!(at(0.5), (0.25 * LIMB_DAMAGE, Part::Limb));
}

#[test]
fn damage_falls_off_between_its_two_distances() {
    let falloff = Falloff {
        near: 0.4,
        near_distance: 10.,
        far_distance: 30.,
        far: 0.2,
    };
    for (distance, damage) in [(0., 0.4), (10., 0.4), (20., 0.3), (30., 0.2), (99., 0.2)] {
        assert!((falloff.at(distance) - damage).abs() < 1e-6, "{distance}");
    }
    assert_eq!(Falloff::flat(0.3).at(5.), 0.3);
}

/// Five rounds, loaded one at a time, with one left.
fn shotgun(reserve: u32) -> Weapon {
    let mut weapon = Weapon::new(WeaponSpec {
        magazine: 5,
        reserve: 10,
        handling: Handling {
            shells: Some(Shells {
                start: 0.4,
                load: 0.4,
                next: 0.6,
                finish: 1.2,
            }),
            ..spec().handling
        },
        ..spec()
    })
    .unwrap();
    weapon.set_ammo(Ammo {
        magazine: 1,
        reserve,
    });
    assert!(weapon.step(RELOAD, DT).reload_started);
    weapon
}

#[test]
fn shells_go_in_one_at_a_time() {
    let mut weapon = shotgun(10);
    idle(&mut weapon, 0.7);
    assert_eq!(weapon.ammo().magazine, 1);
    idle(&mut weapon, 0.15);
    assert_eq!(weapon.ammo().magazine, 2);
    idle(&mut weapon, 0.6);
    assert_eq!(weapon.ammo().magazine, 3);
    // Four shells and the finish: 0.4 + 4 x 0.6 + 1.2 seconds in all.
    assert_eq!(idle(&mut weapon, 2.4), 0);
    assert_eq!(idle(&mut weapon, 0.3), 1);
    assert_eq!((weapon.ammo().magazine, weapon.ammo().reserve), (5, 6));
    let mut last = shotgun(1);
    assert_eq!(idle(&mut last, 0.4 + 0.6 + 1.3), 1);
    assert_eq!((last.ammo().magazine, last.ammo().reserve), (2, 0));
}

#[test]
fn the_trigger_stops_loading_shells_after_the_first() {
    let mut weapon = shotgun(10);
    idle(&mut weapon, 0.5);
    assert!(!weapon.step(PULL, DT).fired);
    idle(&mut weapon, 0.4);
    assert_eq!(weapon.ammo().magazine, 2, "too early to stop");
    // In the second shell, before it is in.
    idle(&mut weapon, 0.2);
    assert!(!weapon.step(PULL, DT).fired);
    assert_eq!(idle(&mut weapon, 1.1), 0);
    assert_eq!(idle(&mut weapon, 0.2), 1);
    assert_eq!((weapon.ammo().magazine, weapon.ammo().reserve), (2, 9));
    assert!(weapon.step(PULL, DT).fired);
}

#[test]
fn a_shot_meets_the_nearest_board_in_front_of_the_level() {
    let shot = Shot {
        shooter: 0,
        origin: [0., 1., 0.],
        direction: [1., 0., 0.],
        range: 50.,
        damage: Falloff::flat(1.),
    };
    let board = |x: f32, z: f32| Board {
        low: [x, 0., z - 0.3],
        high: [x + 0.1, 2., z + 0.3],
    };
    let boards = [board(8., 0.), board(5., 0.), board(3., 1.), board(-4., 0.)];
    assert_eq!(nearest_board(&shot, None, boards), Some((1, 5.)));
    assert_eq!(nearest_board(&shot, Some(5.), boards), None);
    assert_eq!(nearest_board(&shot, None, [board(60., 0.)]), None);
    let over = Shot {
        origin: [0., 2.5, 0.],
        ..shot
    };
    assert_eq!(nearest_board(&over, None, boards), None);
    let inside = Shot {
        origin: [5.05, 1., 0.],
        ..shot
    };
    assert_eq!(nearest_board(&inside, None, boards), Some((1, 0.)));
}
