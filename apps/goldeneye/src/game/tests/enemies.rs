use super::*;
use ge_core::{combat::Part as BodyPart, enemies::DEATH_EVENT};

const FRAME: f32 = 0.05;

fn id(n: u64) -> TriggerId {
    TriggerId::new(n).unwrap()
}

fn enemies(rows: &[(u16, [f32; 3])]) -> Enemies {
    let mut enemies = Enemies::new(Cast::new(), Difficulty::DoubleOSeven);
    let orders = rows
        .iter()
        .map(|&(row, position)| CharacterOrder::Spawn {
            trigger: id(row.into()),
            row,
            position,
            yaw: 0.,
        })
        .collect();
    enemies.follow(orders, &[]).unwrap();
    enemies
}

fn target(position: [f32; 3]) -> Target {
    Target {
        slot: 0,
        body: Body::player(position, 0.),
    }
}

/// A floor at height 0, and a wall along X at `wall` with a gap past x = 3.
fn level(wall: Option<f32>) -> impl Fn([f32; 3], [f32; 3], f32) -> Result<Option<f32>> {
    move |from, way, range| {
        let floor = (way[1] < 0.).then(|| -from[1] / way[1]);
        let wall = wall
            .map(|wall| (wall - from[2]) / way[2])
            .filter(|at| *at >= 0. && from[0] + way[0] * at < 3.);
        Ok([floor, wall]
            .into_iter()
            .flatten()
            .filter(|distance| *distance <= range)
            .min_by(f32::total_cmp))
    }
}

fn events(enemies: &mut Enemies) -> Vec<(TriggerId, CharacterReport)> {
    let mut reports = enemies.take_reports();
    reports.retain(|(_, report)| !matches!(report, CharacterReport::Moved(_)));
    reports
}

fn pose(position: [f32; 3], yaw: f32) -> PlayerPose {
    PlayerPose { position, yaw }
}

#[test]
fn a_guard_tells_its_trigger_what_it_saw_and_hurts_the_player() {
    let mut enemies = enemies(&[(54, [0.; 3])]);
    let player = [target([0., 0., 6.])];
    let mut damage = 0.;
    for _ in 0..100 {
        damage += enemies.step(FRAME, &player, level(None))[0];
    }
    let states: Vec<_> = events(&mut enemies);
    let event = |word| CharacterReport::Event { event: 0x10c, word };
    assert_eq!(
        states,
        [(id(54), event(0x5210_0002)), (id(54), event(0x5210_0006)),]
    );
    let evidence = enemies.evidence();
    assert!(evidence.hits > 0 && evidence.hits <= evidence.shots);
    assert!((damage - evidence.hits as f32 * 0.075 * 0.5).abs() < 1e-3);
    assert_eq!(enemies.seen()[0].position, [0.; 3]);
}

#[test]
fn an_attacker_walks_around_a_wall_and_two_never_share_a_place() {
    let mut enemies = enemies(&[(72, [0.; 3]), (73, [-1., 0., 0.])]);
    let player = [target([0., 0., 12.])];
    let mut before = [0.; 2];
    for _ in 0..600 {
        enemies.step(FRAME, &player, level(Some(4.)));
        let places = [0, 1].map(|at| enemies.seen()[at].position);
        let [a, b] = places;
        assert!((a[0] - b[0]).hypot(a[2] - b[2]) >= RADIUS * 2. - 1e-3);
        for (place, before) in places.iter().zip(&mut before) {
            let [x, y, z] = *place;
            assert!(y.abs() < 1e-4);
            // The room is measured along the way, so less is left at a slant.
            assert!(x >= 3. || z > 4. || z <= 4. - RADIUS * 0.5, "{place:?}");
            let crossed = *before < 4. && z >= 4.;
            assert!(!crossed || x >= 2.95, "{place:?}");
            *before = z;
        }
    }
    assert!(enemies.seen().iter().any(|one| one.position[2] > 4.));
}

#[test]
fn nobody_steps_off_an_edge() {
    let mut enemies = enemies(&[(72, [0.; 3])]);
    for _ in 0..100 {
        enemies.step(FRAME, &[target([0., 0., 20.])], |from, way, range| {
            let over = from[2] < 2. && way[1] < 0.;
            Ok(over.then(|| from[1]).filter(|down| *down <= range))
        });
    }
    let [_, _, z] = enemies.seen()[0].position;
    assert!((1.5..2.).contains(&z), "{z}");
}

#[test]
fn a_killed_enemy_reports_its_death_then_goes_and_its_body_later() {
    let mut enemies = enemies(&[(54, [0.; 3])]);
    let hit = Hit {
        shooter: 0,
        target: 2,
        damage: 0.4,
        part: BodyPart::Head,
        point: [0.; 3],
        distance: 5.,
    };
    let gun = Falloff {
        near: 0.4,
        near_distance: 10.,
        far_distance: 20.,
        far: 0.35,
    };
    enemies.hit(0, &hit, &gun);
    let death = CharacterReport::Event {
        event: DEATH_EVENT,
        word: 0,
    };
    assert_eq!(
        events(&mut enemies),
        [(id(54), death), (id(54), CharacterReport::Gone)]
    );
    assert_eq!(enemies.bodies().count(), 0);
    // Losing its trigger does not take the body away.
    enemies
        .follow(vec![CharacterOrder::Remove(id(54))], &[])
        .unwrap();
    assert_eq!(enemies.seen()[0].dead_seconds, Some(0.));
    enemies.step(BODY_SECONDS, &[], level(None));
    assert!(enemies.seen().is_empty());
}

#[test]
fn a_takedown_needs_reach_height_facing_and_a_clear_way() {
    let mut enemies = enemies(&[(54, [0.; 3]), (58, [0., 0., 0.5])]);
    let ahead = std::f32::consts::PI;
    for (place, yaw, wall) in [
        ([0., 0., 3.], ahead, None),
        ([0., 0.3, 1.5], ahead, None),
        ([0., 0., 1.5], 0., None),
        ([0., 0., 1.5], ahead, Some(1.)),
    ] {
        assert!(!enemies.take_down(0, pose(place, yaw), level(wall)));
    }
    let behind = pose([0., 0., 1.5], ahead);
    assert!(enemies.take_down(0, behind, level(None)));
    // The nearest one falls, and nobody else notices.
    let dead: Vec<_> = enemies
        .seen()
        .iter()
        .map(|one| one.dead_seconds.is_some())
        .collect();
    assert_eq!(dead, [false, true]);
    assert_eq!(enemies.evidence().fighting, 0);
}

#[test]
fn an_enemy_in_combat_cannot_be_taken_down() {
    let mut enemies = enemies(&[(54, [0.; 3])]);
    enemies.hear([0., 0., 1.5], 0);
    enemies.step(FRAME, &[], level(None));
    let near = pose([0., 0., 1.5], std::f32::consts::PI);
    assert!(!enemies.take_down(0, near, level(None)));
}

#[test]
fn a_failed_floor_line_is_no_floor() {
    let mut enemies = enemies(&[(72, [0.; 3])]);
    for _ in 0..20 {
        enemies.step(FRAME, &[target([0., 0., 20.])], |_, way, _| {
            anyhow::ensure!(way[1] >= 0., "no floor");
            Ok(None)
        });
    }
    assert_eq!(enemies.seen()[0].position, [0.; 3]);
}

#[test]
fn a_player_who_dies_goes_back_to_the_start() {
    let mut enemies = enemies(&[]);
    let start = pose([1., 0., 2.], 0.5);
    let far = pose([9., 0., 9.], 0.);
    enemies.hurt_players([0.; 2], [Some(start), None], FRAME);
    assert!(enemies.alive(0));
    enemies.hurt_players([1., 0.], [Some(far), None], FRAME);
    assert!(!enemies.alive(0));
    let back = enemies.hurt_players([0.; 2], [Some(far), None], 5.);
    assert_eq!(back, [Some(start), None]);
    assert_eq!((enemies.alive(0), enemies.health(0)), (true, 1.));
}

#[test]
fn a_failed_line_counts_as_blocked() {
    let mut enemies = enemies(&[(54, [0.; 3])]);
    enemies.step(FRAME, &[target([0., 0., 6.])], |_, _, _| {
        anyhow::bail!("no map")
    });
    assert_eq!(enemies.evidence().saw_player, 0);
    assert!(enemies.evidence().level_query_failures > 0);
}
