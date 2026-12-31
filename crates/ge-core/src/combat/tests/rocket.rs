use super::*;
use anyhow::Result;

const DT: f32 = 1. / 60.;

fn rocket(drop: f32) -> Rocket {
    let shot = Shot {
        shooter: 0,
        origin: [0., 1., 0.],
        direction: [0., 0., 1.],
        range: 0.,
        damage: Falloff::flat(1.),
    };
    let flight = Flight {
        speed: 20.,
        drop,
        life: 2.,
    };
    Rocket::new(&shot, flight)
}
fn open(_: [f32; 3], _: [f32; 3], _: f32) -> Result<Option<Contact>> {
    Ok(None)
}
fn wall(from: [f32; 3], way: [f32; 3], length: f32) -> Result<Option<Contact>> {
    let distance = (10. - from[2]) / way[2];
    Ok((0. ..=length).contains(&distance).then_some(Contact {
        distance,
        normal: [0., 0., -1.],
    }))
}
fn body(z: f32) -> Body {
    Body::player([0., 0., z], 0.)
}

#[test]
fn it_flies_straight_and_vanishes_when_old() {
    let mut rocket = rocket(0.);
    for _ in 0..60 {
        assert_eq!(rocket.step(DT, &[], open).unwrap(), RocketStep::Flying);
    }
    assert!((rocket.position[2] - 20.).abs() < 1e-2 && rocket.position[1] == 1.);
    let last = (0..61).map(|_| rocket.step(DT, &[], open).unwrap()).last();
    assert_eq!(last, Some(RocketStep::Gone));
}

#[test]
fn a_dropping_round_falls_as_it_flies() {
    let mut round = rocket(9.81);
    for _ in 0..60 {
        round.step(DT, &[], open).unwrap();
    }
    assert!((round.position[1] - (1. - 9.81 / 2.)).abs() < 0.1);
}

#[test]
fn it_bursts_just_in_front_of_a_wall() {
    let mut rocket = rocket(0.);
    let mut frames = 0;
    while rocket.step(DT, &[], wall).unwrap() == RocketStep::Flying {
        frames += 1;
        assert!(frames < 60);
    }
    assert!((9.9..10.).contains(&rocket.position[2]));
}

#[test]
fn it_hits_the_other_player_and_not_its_owner() {
    let bodies = [(0, body(0.)), (1, body(5.))];
    let mut rocket = rocket(0.);
    let end = loop {
        match rocket.step(DT, &bodies, wall).unwrap() {
            RocketStep::Flying => {}
            end => break end,
        }
    };
    let RocketStep::Burst(Some(hit)) = end else {
        panic!("{end:?}");
    };
    assert_eq!((hit.shooter, hit.target, hit.damage), (0, 1, 1.));
    assert!((rocket.position[2] - 4.65).abs() < 0.01);
}
