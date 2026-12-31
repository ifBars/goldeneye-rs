use super::*;

const FRAME: f32 = 0.05;

fn enemy(role: Role) -> Enemy {
    let entrance = Entrance {
        position: [0.; 3],
        yaw: 0.,
        role,
    };
    Enemy::new(entrance, SOLDIER).unwrap()
}

fn player(x: f32, z: f32) -> Target {
    Target {
        slot: 0,
        body: Body::player([x, 0., z], 0.),
    }
}

/// Runs for a time, applying the walk, and returns every step.
fn run(enemy: &mut Enemy, seconds: f32, targets: &[Target], clear: bool) -> Vec<Step> {
    (0..(seconds / FRAME).round() as usize)
        .map(|_| {
            let step = enemy.step(
                FRAME,
                &mut Surroundings {
                    targets,
                    clear: &mut |_, _| clear,
                    draw: &mut || 0.,
                },
            );
            let [x, y, z] = enemy.position();
            enemy.set_position([x + step.walk[0], y, z + step.walk[1]]);
            step
        })
        .collect()
}

fn signals(steps: &[Step]) -> Vec<Signal> {
    steps.iter().flat_map(|step| step.signals.clone()).collect()
}

fn shots(steps: &[Step]) -> usize {
    steps.iter().filter(|step| step.shot.is_some()).count()
}

#[test]
fn a_guard_ignores_a_player_behind_it_out_of_reach_or_hidden() {
    let mut guard = enemy(Role::Guard);
    for (target, clear) in [
        (player(0., -5.), true),
        (player(0., 50.), true),
        (player(0., 5.), false),
    ] {
        let steps = run(&mut guard, 1., &[target], clear);
        assert_eq!((signals(&steps), shots(&steps)), (vec![], 0));
    }
    assert_eq!(guard.mood(), Mood::Calm);
}

#[test]
fn a_guard_that_sees_the_player_fights_and_says_so_once() {
    let mut guard = enemy(Role::Guard);
    let target = player(3., 5.);
    let steps = run(&mut guard, 6., &[target], true);
    assert_eq!(steps[0].signals, [Signal::SawPlayer]);
    assert_eq!(signals(&steps), [Signal::SawPlayer, Signal::Fighting]);
    let first = steps.iter().position(|step| step.shot.is_some()).unwrap();
    assert!(first as f32 * FRAME >= SOLDIER.reaction_seconds - 2. * FRAME);
    // The first shot brings the second state on the next update.
    assert_eq!(steps[first + 1].signals, [Signal::Fighting]);
    assert!((guard.yaw() - 3f32.atan2(5.)).abs() < 0.01);
    assert_eq!(guard.position(), [0.; 3]);
}

#[test]
fn an_enemy_without_a_shot_says_it_fights_after_three_and_a_half_seconds() {
    let mut attacker = enemy(Role::Attacker);
    let steps = run(&mut attacker, 5., &[player(0., 90.)], false);
    let sent = steps
        .iter()
        .position(|step| step.signals == [Signal::Fighting])
        .unwrap();
    assert!(((sent + 1) as f32 * FRAME - 3.5).abs() <= FRAME + 1e-3);
    assert_eq!(signals(&steps).len(), 1);
    assert_eq!(shots(&steps), 0);
}

#[test]
fn sight_is_reported_again_after_it_was_lost() {
    let mut guard = enemy(Role::Guard);
    let target = [player(0., 5.)];
    let mut seen = 0;
    for clear in [true, true, false, true] {
        let steps = run(&mut guard, 0.5, &target, clear);
        seen += signals(&steps)
            .iter()
            .filter(|signal| **signal == Signal::SawPlayer)
            .count();
    }
    assert_eq!(seen, 2);
}

#[test]
fn an_attacker_walks_to_a_player_it_cannot_see_and_stops_short_of_one_it_can() {
    let mut attacker = enemy(Role::Attacker);
    run(&mut attacker, 2., &[player(0., -20.)], false);
    let [_, _, z] = attacker.position();
    assert!((z + 2. * SOLDIER.walk_speed).abs() < 0.2, "{z}");
    run(&mut attacker, 20., &[player(0., -20.)], true);
    let [_, _, z] = attacker.position();
    assert!((z + 20. - SOLDIER.keep_distance).abs() < 0.1, "{z}");
}

#[test]
fn shots_go_at_the_chest_in_volleys_and_never_run_out() {
    let mut guard = enemy(Role::Guard);
    let target = player(0., 5.);
    let steps = run(&mut guard, 120., &[target], true);
    let shot = steps.iter().find_map(|step| step.shot).unwrap();
    let end = crate::combat::resolve_shot(&shot, None, &[(0, target.body)]);
    assert!(
        matches!(end, crate::combat::ShotEnd::Player(hit) if hit.part == Part::Torso && hit.target == 0)
    );
    let total = SOLDIER.weapon.magazine + SOLDIER.weapon.reserve;
    assert!(shots(&steps) > 0);
    let last = steps.iter().rposition(|step| step.shot.is_some()).unwrap();
    assert!(last as f32 * FRAME > 115., "{} of {total}", shots(&steps));
}

#[test]
fn a_hit_from_behind_starts_the_fight_and_the_last_one_ends_it() {
    let mut guard = enemy(Role::Guard);
    let behind = [player(0., -5.)];
    assert_eq!(guard.hurt(0.4, 0), None);
    let steps = run(&mut guard, 1.5, &behind, true);
    assert_eq!(guard.mood(), Mood::Combat);
    assert!(signals(&steps).contains(&Signal::SawPlayer));
    assert_eq!(guard.hurt(0.7, 0), Some(Signal::Died));
    assert_eq!(guard.hurt(0.7, 0), None);
    let steps = run(&mut guard, 1., &behind, true);
    assert!(steps.iter().all(|step| *step == Step::default()));
    assert!(guard.body().is_none());
    assert!((guard.dead_seconds().unwrap() - 1.).abs() < 1e-3);
}

#[test]
fn signals_carry_the_original_events() {
    assert_eq!(Signal::SawPlayer.event(), (0x10c, Some(0x5210_0002)));
    assert_eq!(Signal::Fighting.event(), (0x10c, Some(0x5210_0006)));
    assert_eq!(Signal::Died.event(), (0x103, None));
}

#[test]
fn bad_numbers_are_refused() {
    let entrance = Entrance {
        position: [f32::NAN, 0., 0.],
        yaw: 0.,
        role: Role::Guard,
    };
    assert!(Enemy::new(entrance, SOLDIER).is_err());
    let entrance = Entrance {
        position: [0.; 3],
        ..entrance
    };
    let weak = Traits {
        volley: 0,
        ..SOLDIER
    };
    assert!(Enemy::new(entrance, weak).is_err());
}

#[test]
fn a_calm_guard_sees_a_narrow_way_ahead_and_wider_up_close() {
    for (target, sees) in [
        (player(0., 13.), true),
        (player(0., 15.), false),
        (player(6., 5.), false),
        (player(3., 0.5), true),
    ] {
        let mut guard = enemy(Role::Guard);
        let steps = run(&mut guard, FRAME, &[target], true);
        assert_eq!(!signals(&steps).is_empty(), sees, "{target:?}");
    }
}

#[test]
fn a_noise_rouses_only_who_can_hear_it() {
    let place = [0., 0., -30.];
    let mut guard = enemy(Role::Guard);
    guard.rouse(place, 20., 0);
    run(&mut guard, FRAME, &[player(0., -30.)], false);
    assert_eq!(guard.mood(), Mood::Calm);
    guard.rouse(place, SHOT_LOUDNESS, 0);
    run(&mut guard, 2., &[player(0., -30.)], false);
    assert_eq!(guard.mood(), Mood::Combat);
    assert!(guard.yaw().abs() > 3.);
}

#[test]
fn a_head_hit_kills_only_within_the_gun_s_far_distance() {
    let gun = Falloff {
        near: 0.4,
        near_distance: 10.,
        far_distance: 20.,
        far: 0.35,
    };
    let hit = |part, distance| Hit {
        shooter: 0,
        target: 2,
        damage: 0.,
        part,
        point: [0.; 3],
        distance,
    };
    let at = |part, distance| damage(&hit(part, distance), &gun, Difficulty::DoubleOSeven);
    assert_eq!(at(Part::Head, 19.), 1.);
    assert_eq!(at(Part::Head, 21.), 0.35);
    assert_eq!(at(Part::Torso, 5.), 0.4);
    assert!((at(Part::Limb, 5.) - 0.24).abs() < 1e-6);
}

#[test]
fn the_drawing_side_can_follow_shots_reloads_and_hits() {
    let mut guard = enemy(Role::Guard);
    let target = [player(0., 5.)];
    let steps = run(&mut guard, 1.5, &target, true);
    assert_eq!(guard.shots() as usize, shots(&steps));
    assert_eq!(guard.shots(), SOLDIER.volley);
    guard.hurt(0.1, 0);
    run(&mut guard, 0.5, &target, true);
    assert!((guard.hit_seconds().unwrap() - 0.5).abs() < 1e-3);
    let mut reloaded = false;
    for _ in 0..400 {
        run(&mut guard, FRAME, &target, true);
        reloaded |= guard.reload_seconds().is_some();
    }
    assert!(reloaded);
}

#[test]
fn a_player_recovers_after_a_while_and_returns_after_dying() {
    let mut vitals = Vitals::default();
    assert_eq!(vitals.step(0.5, FRAME), None);
    vitals.step(0., 3.9);
    assert_eq!(vitals.health(), 0.5);
    vitals.step(0., 1.);
    assert!((vitals.health() - 0.662).abs() < 1e-4);
    assert_eq!(vitals.step(1., FRAME), Some(VitalsEvent::Died));
    assert!(!vitals.alive());
    assert_eq!(vitals.step(1., 4.), None);
    assert_eq!(vitals.step(0., 1.), Some(VitalsEvent::Returned));
    assert_eq!((vitals.alive(), vitals.health()), (true, 1.));
}

#[test]
fn a_new_target_gets_the_reaction_time_again() {
    let mut guard = enemy(Role::Guard);
    let first = player(0., 5.);
    let steps = run(&mut guard, SOLDIER.reaction_seconds - FRAME, &[first], true);
    assert_eq!(shots(&steps), 0);
    let second = Target { slot: 1, ..first };
    let steps = run(&mut guard, 2., &[second], true);
    let shot = steps.iter().position(|step| step.shot.is_some()).unwrap();
    assert!(shot as f32 * FRAME >= SOLDIER.reaction_seconds - 2. * FRAME);
}
