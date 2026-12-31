use super::*;
use ge_core::combat::{Falloff, Flight, Shot};

type Line = ([f32; 3], [f32; 3], f32);

fn open(_: [f32; 3], _: [f32; 3], _: f32) -> Result<Option<Contact>> {
    Ok(None)
}

/// A wall across the way at x = 1.
fn wall(origin: [f32; 3], direction: [f32; 3], length: f32) -> Result<Option<Contact>> {
    let distance = (1. - origin[0]) / direction[0];
    Ok((0. ..=length).contains(&distance).then_some(Contact {
        distance,
        normal: [-1., 0., 0.],
    }))
}

/// The damage to both players of a grenade that goes off at the origin.
fn burst(
    feet: [Option<[f32; 3]>; 2],
    trace: impl Fn([f32; 3], [f32; 3], f32) -> Result<Option<Contact>>,
) -> Vec<Damage> {
    let mut grenades = LiveGrenades::default();
    grenades.add(Frag::dropped(0, [0.; 3], 0.01));
    let bodies: Vec<_> = feet
        .into_iter()
        .enumerate()
        .filter_map(|(slot, feet)| Some((slot, Body::player(feet?, 0.))))
        .collect();
    let damage = grenades.step(0.1, &bodies, trace);
    assert_eq!(grenades.drawn()[0].unwrap().blast, Some(0.));
    damage
}

#[test]
fn a_blast_hurts_the_thrower_and_the_other_player_by_distance() {
    let hits = burst([Some([2., 0., 0.]), Some([0., 0., 4.5])], open);
    let hits: Vec<_> = hits
        .iter()
        .map(|hit| (hit.attacker, hit.victim, hit.amount))
        .collect();
    assert_eq!(hits, [(Some(0), 0, 1.5), (Some(0), 1, 0.75)]);
    assert!(burst([None, Some([0., 0., 6.1])], open).is_empty());
}

#[test]
fn a_wall_protects_except_right_below_the_blast() {
    assert!(burst([Some([2., 0., 0.]), None], wall).is_empty());
    assert_eq!(burst([Some([-2., 0., 0.]), None], wall).len(), 1);
    let everywhere = |_, _, _| {
        Ok(Some(Contact {
            distance: 0.,
            normal: [0., 1., 0.],
        }))
    };
    assert_eq!(burst([Some([0.5, -1.5, 0.]), None], everywhere).len(), 1);
    assert!(burst([Some([0.5, 0.5, 0.]), None], everywhere).is_empty());
}

#[test]
fn cover_is_tested_from_above_the_blast_to_a_metre_up() {
    let lines = std::cell::RefCell::new(Vec::<Line>::new());
    burst([Some([4., 0., 0.]), None], |origin, direction, length| {
        lines.borrow_mut().push((origin, direction, length));
        Ok(None)
    });
    let (origin, direction, length) = *lines.borrow().last().unwrap();
    assert_eq!(origin, [0., 0.25, 0.]);
    assert!((origin[1] + direction[1] * length - 1.).abs() < 1e-5);
}

#[test]
fn a_failed_level_query_neither_stops_the_grenade_nor_the_game() {
    let mut grenades = LiveGrenades::default();
    grenades.add(Frag::thrown(1, [0.; 3], [0., 0., 1.], None, 1.));
    let broken = |_, _, _| -> Result<Option<Contact>> { anyhow::bail!("no level") };
    for _ in 0..5 {
        assert!(grenades.step(0.1, &[], broken).is_empty());
    }
    assert!(grenades.query_failed);
    assert!(grenades.drawn()[0].unwrap().position[2] > 9.);
}

#[test]
fn a_blast_fades() {
    let mut grenades = LiveGrenades::default();
    grenades.add(Frag::dropped(0, [0.; 3], 0.));
    grenades.step(0., &[], open);
    grenades.step(0.25, &[], open);
    assert_eq!(grenades.drawn()[0].unwrap().blast, Some(0.5));
    grenades.step(0.3, &[], open);
    assert_eq!(grenades.drawn(), [None; MAX_DRAWN]);
}

#[test]
fn every_drawn_blast_fits_the_renderer() {
    let blast = Some(Drawn {
        position: [0.; 3],
        blast: Some(0.5),
    });
    let blocks = blocks(&[blast; MAX_DRAWN]);
    assert!(blocks.len() <= ge_render::figure::Figures::BLOCKS);
}

#[test]
fn a_rocket_hits_and_then_bursts_on_everyone_near() {
    let shot = Shot {
        shooter: 0,
        origin: [0., 1., 0.],
        direction: [1., 0., 0.],
        range: 100.,
        damage: Falloff::flat(1.),
    };
    let flight = Flight {
        speed: 20.,
        drop: 0.,
        life: 10.,
    };
    let bodies = [
        (0, Body::player([0.; 3], 0.)),
        (1, Body::player([3., 0., 0.], 0.)),
    ];
    let mut grenades = LiveGrenades::default();
    grenades.launch(Rocket::new(&shot, flight));
    let mut damage = Vec::new();
    for _ in 0..20 {
        damage.extend(grenades.step(1. / 60., &bodies, open));
    }
    let victims: Vec<_> = damage.iter().map(|hit| (hit.victim, hit.amount)).collect();
    assert_eq!(victims.len(), 3, "{victims:?}");
    assert_eq!(victims[0], (1, 1.));
    assert_eq!(victims[1].0, 0);
    assert!(victims[1].1 > 0. && victims[1].1 < 1.5);
    assert_eq!(victims[2], (1, 1.5));
}
