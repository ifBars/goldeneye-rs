use super::*;
use crate::mission::fixtures;

const LEVEL: u32 = 0x01a2_00a5;

fn versus() -> Versus {
    let map =
        MissionContext::maps_from_resource(fixtures::startpoint_resource(LEVEL, 0x0500_00a5, &[]));
    let spawns = [0., 50.]
        .map(|x| Pose {
            position: [x, 2., 0.],
            yaw: 0.,
        })
        .to_vec();
    Versus::new(map, LEVEL, spawns, Rules::DEFAULT, 1).unwrap()
}

fn standing(heights: [f32; 2]) -> [PlayerPose; 2] {
    [(0., heights[0]), (50., heights[1])].map(|(x, y)| PlayerPose {
        position: [x, y, 0.],
        yaw: 0.,
    })
}

const FLOOR: [f32; 2] = [2.; 2];

#[test]
fn the_first_step_spawns_both_players_and_opens_input() {
    let mut versus = versus();
    assert_eq!(versus.entrance().unwrap().position, [0., 2., 0.]);
    versus.enter();
    assert!(versus.entrance().is_none());
    assert!(!versus.can_act(0));
    let events = versus
        .step(0.016, standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    assert_eq!(events.len(), 2);
    assert!(versus.can_act(0) && versus.can_act(1));
    assert_eq!(versus.health(1), Some(1.));
}

#[test]
fn falling_out_of_the_map_costs_a_point() {
    let mut versus = versus();
    versus
        .step(0., standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    versus
        .step(2., standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    let events = versus
        .step(0., standing([2., -40.]), [true, false], Vec::new(), None)
        .unwrap();
    assert_eq!(
        events,
        [Event::Died {
            slot: 1,
            killer: None
        }]
    );
    assert!(!versus.alive(1) && versus.alive(0));
    assert_eq!(versus.evidence().scores, [0, -1]);
    assert_eq!(versus.evidence().deaths, 1);
}

#[test]
fn a_drop_that_lands_or_is_short_does_not_kill() {
    let mut versus = versus();
    versus
        .step(0., standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    versus
        .step(2., standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    let mut drop = |height, landed| {
        let poses = standing([2., height]);
        versus
            .step(0., poses, [true, landed], Vec::new(), None)
            .unwrap()
    };
    assert!(drop(-10., false).is_empty());
    assert!(drop(-10., true).is_empty(), "standing lower down");
    assert!(drop(-24., false).is_empty(), "measured from the new floor");
    assert_eq!(drop(-26., false).len(), 1);
}

#[test]
fn a_test_run_shows_the_result_and_then_starts_again() {
    let mut versus = versus();
    versus
        .step(0., standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    let limit = Rules::DEFAULT.time_limit_seconds.unwrap();
    let events = versus
        .step(limit, standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    assert_eq!(events, [Event::Ended { winner: None }]);
    assert!(versus.status(0).unwrap().result.is_some());
    assert!(
        versus
            .step(
                RESTART_SECONDS - 1.,
                standing(FLOOR),
                [true; 2],
                Vec::new(),
                None
            )
            .unwrap()
            .is_empty()
    );
    let events = versus
        .step(2., standing(FLOOR), [true; 2], Vec::new(), None)
        .unwrap();
    assert_eq!(events.len(), 2);
    assert!(versus.status(0).unwrap().result.is_none());
}

#[test]
fn a_finished_match_leaves_once_both_players_continue() {
    let mut versus = versus();
    let mut step = |seconds, held| {
        let held = Some([Some(held); MAX_PLAYERS]);
        versus
            .step(seconds, standing(FLOOR), [true; 2], Vec::new(), held)
            .unwrap();
        versus.evidence().left
    };
    step(0., false);
    step(Rules::DEFAULT.time_limit_seconds.unwrap(), false);
    assert!(!step(20., false), "it waits for the players");
    assert!(!step(0.1, true));
    assert!(step(1., false));
}

#[test]
fn a_level_without_spawn_points_is_refused() {
    let map =
        MissionContext::maps_from_resource(fixtures::startpoint_resource(LEVEL, 0x0500_00a5, &[]));
    assert!(Versus::new(map, LEVEL, Vec::new(), Rules::DEFAULT, 1).is_err());
}
