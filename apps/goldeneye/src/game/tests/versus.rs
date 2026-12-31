use super::*;
use crate::mission::fixtures;

fn versus() -> Versus {
    let map = MissionContext::maps_from_resource(fixtures::startpoint_resource(
        DEFAULT_LEVEL,
        0x0500_00a5,
        &[],
    ));
    let spawns = [0., 50.]
        .map(|x| Pose {
            position: [x, 2., 0.],
            yaw: 0.,
        })
        .to_vec();
    Versus::new(map, DEFAULT_LEVEL, spawns, 1).unwrap()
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
    let events = versus.step(0.016, standing(FLOOR), Vec::new()).unwrap();
    assert_eq!(events.len(), 2);
    assert!(versus.can_act(0) && versus.can_act(1));
    assert_eq!(versus.health(1), Some(1.));
}

#[test]
fn falling_out_of_the_map_kills_without_a_score() {
    let mut versus = versus();
    versus.step(0., standing(FLOOR), Vec::new()).unwrap();
    versus.step(2., standing(FLOOR), Vec::new()).unwrap();
    let events = versus.step(0., standing([2., -40.]), Vec::new()).unwrap();
    assert_eq!(
        events,
        [Event::Died {
            slot: 1,
            killer: None
        }]
    );
    assert!(!versus.alive(1) && versus.alive(0));
    assert_eq!(versus.evidence().scores, [0, 0]);
    assert_eq!(versus.evidence().deaths, 1);
}

#[test]
fn a_finished_match_shows_its_result_and_then_starts_again() {
    let mut versus = versus();
    versus.step(0., standing(FLOOR), Vec::new()).unwrap();
    let limit = Rules::STAND_IN.time_limit_seconds.unwrap();
    let events = versus.step(limit, standing(FLOOR), Vec::new()).unwrap();
    assert_eq!(events, [Event::Ended { winner: None }]);
    assert!(versus.status(0).unwrap().result.is_some());
    assert!(
        versus
            .step(RESTART_SECONDS - 1., standing(FLOOR), Vec::new())
            .unwrap()
            .is_empty()
    );
    let events = versus.step(2., standing(FLOOR), Vec::new()).unwrap();
    assert_eq!(events.len(), 2);
    assert!(versus.status(0).unwrap().result.is_none());
}

#[test]
fn a_level_without_spawn_points_is_refused() {
    let map = MissionContext::maps_from_resource(fixtures::startpoint_resource(
        DEFAULT_LEVEL,
        0x0500_00a5,
        &[],
    ));
    assert!(Versus::new(map, DEFAULT_LEVEL, Vec::new(), 1).is_err());
}
