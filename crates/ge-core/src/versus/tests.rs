use super::*;

const AWAY: [Pose; 2] = [at(0.), at(30.)];

const fn at(x: f32) -> Pose {
    Pose {
        position: [x, 0., 0.],
        yaw: 0.,
    }
}

fn poses() -> Vec<Pose> {
    (0..6).map(|index| at(index as f32 * 10.)).collect()
}

fn rules() -> Rules {
    Rules {
        target_score: 2,
        spawn_protection_seconds: 0.,
        ..Rules::DEFAULT
    }
}

fn started(rules: Rules) -> Match {
    let mut game = Match::new(rules, poses(), 7).unwrap();
    assert_eq!(game.step(0., &AWAY).unwrap().len(), 2);
    game
}

fn shot(attacker: usize, victim: usize, amount: f32) -> Damage {
    Damage {
        attacker: Some(attacker),
        victim,
        amount,
        cause: Cause::Melee,
    }
}

#[test]
fn first_step_spawns_everyone_apart_at_full_health() {
    let mut game = Match::new(rules(), poses(), 1).unwrap();
    assert!(!game.can_act(0));
    let events = game.step(0.016, &AWAY).unwrap();
    let [
        Event::Spawned { slot: 0, pose: a },
        Event::Spawned { slot: 1, pose: b },
    ] = events[..]
    else {
        panic!("unexpected events {events:?}");
    };
    assert!((a.position[0] - b.position[0]).abs() >= 10.);
    assert!(game.can_act(0) && game.can_act(1));
    assert_eq!(game.health(1), Some(1.));
    assert_eq!(game.health(2), None);
}

#[test]
fn a_kill_scores_and_the_victim_returns_after_the_delay() {
    let mut game = started(rules());
    assert!(game.apply_hits(&[shot(0, 1, 0.4)]).unwrap().is_empty());
    assert_eq!(
        game.apply_hits(&[shot(0, 1, 0.7)]).unwrap(),
        [Event::Died {
            slot: 1,
            killer: Some(0)
        }]
    );
    assert!(!game.can_act(1));
    let status = game.status(1).unwrap();
    assert_eq!((status.score, status.opponent_score), (0, 1));
    assert_eq!(status.respawn_seconds, Some(4.5));
    // Hits on a dead player do nothing.
    assert!(game.apply_hits(&[shot(0, 1, 1.)]).unwrap().is_empty());
    assert_eq!(game.status(0).unwrap().score, 1);
    assert!(game.step(4.4, &AWAY).unwrap().is_empty());
    let events = game.step(0.2, &AWAY).unwrap();
    let [Event::Spawned { slot: 1, pose }] = events[..] else {
        panic!("unexpected events {events:?}");
    };
    // The survivor stands at zero and points within 15 units are too near.
    assert!(pose.position[0] >= 20.);
    assert_eq!(game.health(1), Some(1.));
    assert_eq!(game.deaths(1), Some(1));
}

#[test]
fn almost_no_health_is_death() {
    let mut game = started(rules());
    assert_eq!(game.apply_hits(&[shot(0, 1, 0.9995)]).unwrap().len(), 1);
    assert_eq!(game.health(1), Some(0.));
}

#[test]
fn simultaneous_kills_both_score_and_can_draw() {
    let mut game = started(Rules {
        target_score: 1,
        ..rules()
    });
    let events = game.apply_hits(&[shot(0, 1, 1.), shot(1, 0, 1.)]).unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[2], Event::Ended { winner: None });
    assert_eq!(game.status(0).unwrap().result, Some(MatchResult::Draw));
}

#[test]
fn reaching_the_target_ends_the_match_until_restart() {
    let mut game = started(Rules {
        target_score: 1,
        ..rules()
    });
    let events = game.apply_hits(&[shot(1, 0, 1.)]).unwrap();
    assert_eq!(events[1], Event::Ended { winner: Some(1) });
    assert!(game.is_over() && !game.can_act(1));
    assert_eq!(game.status(0).unwrap().result, Some(MatchResult::Lost));
    assert_eq!(game.status(0).unwrap().respawn_seconds, None);
    assert_eq!(game.status(1).unwrap().result, Some(MatchResult::Won));
    assert!(game.apply_hits(&[shot(0, 1, 1.)]).unwrap().is_empty());
    assert!(game.step(10., &AWAY).unwrap().is_empty());
    game.restart();
    assert_eq!(game.step(0., &AWAY).unwrap().len(), 2);
    assert_eq!(game.status(1).unwrap().score, 0);
}

#[test]
fn the_clock_ends_the_match_for_the_leader() {
    let mut game = started(Rules {
        time_limit_seconds: Some(10.),
        ..rules()
    });
    game.apply_hits(&[shot(0, 1, 1.)]).unwrap();
    assert_eq!(game.status(0).unwrap().remaining_seconds, Some(10.));
    assert_eq!(
        game.step(10., &AWAY).unwrap(),
        [Event::Ended { winner: Some(0) }]
    );
}

#[test]
fn own_and_world_kills_cost_a_point() {
    let mut game = started(rules());
    let world = Damage {
        attacker: None,
        victim: 1,
        amount: 1.,
        cause: Cause::Fall,
    };
    let events = game.apply_hits(&[shot(0, 0, 1.), world]).unwrap();
    assert!(
        events
            .iter()
            .all(|event| matches!(event, Event::Died { killer: None, .. }))
    );
    assert_eq!(events.len(), 2);
    assert_eq!(game.status(0).unwrap().score, -1);
    assert_eq!(game.status(1).unwrap().score, -1);
}

#[test]
fn protection_blocks_damage_and_then_expires() {
    let mut game = started(Rules {
        spawn_protection_seconds: 1.,
        ..rules()
    });
    assert!(game.apply_hits(&[shot(0, 1, 1.)]).unwrap().is_empty());
    assert_eq!(game.health(1), Some(1.));
    game.step(1., &AWAY).unwrap();
    assert_eq!(game.apply_hits(&[shot(0, 1, 1.)]).unwrap().len(), 1);
}

#[test]
fn health_returns_only_after_the_delay() {
    let mut game = started(rules());
    game.apply_hits(&[shot(0, 1, 0.5)]).unwrap();
    game.step(4., &AWAY).unwrap();
    assert_eq!(game.health(1), Some(0.5));
    game.step(1., &AWAY).unwrap();
    assert_eq!(game.health(1), Some(0.68));
    // Another hit starts the wait again.
    game.apply_hits(&[shot(0, 1, 0.18)]).unwrap();
    game.step(3.9, &AWAY).unwrap();
    assert_eq!(game.health(1), Some(0.5));
    game.step(5., &AWAY).unwrap();
    assert_eq!(game.health(1), Some(1.));
}

#[test]
fn equal_seeds_choose_equal_spawns() {
    let run = |seed| {
        let mut game = Match::new(rules(), poses(), seed).unwrap();
        (0..8)
            .flat_map(|_| {
                game.restart();
                game.step(0., &AWAY).unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(run(3), run(3));
    assert_ne!(run(3), run(4));
}

#[test]
fn invalid_setup_and_input_are_refused() {
    assert!(Match::new(rules(), Vec::new(), 0).is_err());
    let players = |players| Rules { players, ..rules() };
    assert!(Match::new(players(0), poses(), 0).is_err());
    assert!(Match::new(players(5), poses(), 0).is_err());
    let broken = Rules {
        respawn_seconds: f32::NAN,
        ..rules()
    };
    assert!(Match::new(broken, poses(), 0).is_err());
    let mut game = started(rules());
    assert!(game.apply_hits(&[shot(0, 2, 1.)]).is_err());
    assert!(game.apply_hits(&[shot(0, 1, f32::NAN)]).is_err());
    assert_eq!(game.health(1), Some(1.));
    assert!(game.step(-1., &AWAY).is_err());
    assert!(game.step(0.1, &AWAY[..1]).is_err());
}

fn lives_left(game: &Match) -> [Option<u32>; 2] {
    let standings = game.status(0).unwrap().standings;
    [0, 1].map(|slot: usize| standings[slot].unwrap().lives)
}

fn lives() -> Rules {
    Rules {
        lives: Some(2),
        ..rules()
    }
}

#[test]
fn the_last_player_with_a_life_left_wins() {
    let mut game = started(lives());
    game.apply_hits(&[shot(0, 1, 1.)]).unwrap();
    let status = game.status(1).unwrap();
    assert_eq!(lives_left(&game), [Some(2), Some(1)]);
    assert_eq!(status.respawn_seconds, Some(4.5));
    assert_eq!(game.step(5., &AWAY).unwrap().len(), 1);
    let events = game.apply_hits(&[shot(0, 1, 1.)]).unwrap();
    assert_eq!(events[1], Event::Ended { winner: Some(0) });
    assert_eq!(game.status(1).unwrap().result, Some(MatchResult::Lost));
    game.restart();
    assert_eq!(game.step(0., &AWAY).unwrap().len(), 2);
    assert_eq!(lives_left(&game), [Some(2); 2]);
}

#[test]
fn points_do_not_end_a_match_with_lives_and_a_player_out_stays_out() {
    let mut game = Match::new(
        Rules {
            players: 3,
            lives: Some(1),
            target_score: 1,
            ..rules()
        },
        poses(),
        7,
    )
    .unwrap();
    let away = [at(0.), at(30.), at(50.)];
    game.step(0., &away).unwrap();
    assert_eq!(game.apply_hits(&[shot(0, 1, 1.)]).unwrap().len(), 1);
    assert!(!game.is_over());
    assert_eq!(game.status(1).unwrap().respawn_seconds, None);
    assert!(game.step(10., &away).unwrap().is_empty());
    assert!(!game.alive(1));
}

#[test]
fn time_gives_a_match_with_lives_to_the_player_with_more_left() {
    let mut game = started(lives());
    // A fall costs the first player a life.
    game.apply_hits(&[Damage {
        attacker: None,
        victim: 0,
        amount: 1.,
        cause: Cause::Fall,
    }])
    .unwrap();
    assert_eq!(
        game.step(600., &AWAY).unwrap(),
        [Event::Ended { winner: Some(1) }]
    );
}

#[test]
fn lives_need_a_life_and_an_opponent() {
    for (players, count) in [(2, 0), (1, 2)] {
        let rules = Rules {
            players,
            lives: Some(count),
            ..rules()
        };
        assert!(Match::new(rules, poses(), 1).is_err());
    }
}

#[test]
fn status_lists_everyone_and_who_killed_whom() {
    let mut game = started(rules());
    assert_eq!(game.status(1).unwrap().death, None);
    game.apply_hits(&[shot(0, 1, 1.)]).unwrap();
    game.step(1., &AWAY).unwrap();
    let status = game.status(1).unwrap();
    assert_eq!(
        status.death,
        Some(Death {
            killer: Some(0),
            seconds: 1.
        })
    );
    let row = |kills, deaths, score| {
        Some(Standing {
            kills,
            deaths,
            score,
            lives: None,
        })
    };
    assert_eq!(status.standings, [row(1, 0, 1), row(0, 1, 0), None, None]);
    // A suicide costs a point without being a kill for anyone.
    game.apply_hits(&[Damage {
        attacker: None,
        ..shot(0, 0, 1.)
    }])
    .unwrap();
    let status = game.status(0).unwrap();
    assert_eq!(status.standings[0], row(1, 1, 0));
    assert_eq!(status.death.unwrap().killer, None);
}

#[test]
fn time_since_the_end_runs_until_the_restart() {
    let mut game = started(rules());
    assert_eq!(game.status(0).unwrap().ended_seconds, None);
    game.step(600., &AWAY).unwrap();
    game.step(3., &AWAY).unwrap();
    let status = game.status(0).unwrap();
    assert_eq!((status.ended_seconds, status.death), (Some(3.), None));
    game.restart();
    assert_eq!(game.ended_seconds(), 0.);
}
