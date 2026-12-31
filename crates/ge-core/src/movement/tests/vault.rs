use crate::movement::vault::{Edge, Kind, Vault};
use std::f32::consts::{FRAC_PI_2, PI};

/// A barrier along x at `z`, as high as a waist.
fn line(kind: Kind, z: f32) -> Edge {
    Edge {
        kind,
        points: vec![[-2., 1., z], [2., 1., z]],
    }
}
fn open(_: [f32; 3], way: [f32; 3], _: f32) -> Option<f32> {
    // A floor at zero under everything, seen from 0.3 above the line.
    (way[1] < 0.).then_some(1.3)
}
fn run(mut vault: Vault) -> (Vec<[f32; 3]>, f32, f32) {
    let mut path = Vec::new();
    let mut seconds = 0.;
    loop {
        let (feet, yaw) = vault.step(1. / 60.);
        path.push(feet);
        seconds += 1. / 60.;
        if vault.finished() {
            return (path, yaw, seconds);
        }
    }
}

#[test]
fn stored_kinds_name_their_moves() {
    assert_eq!(Kind::from_raw(0x05), Some(Kind::Vault));
    assert_eq!(Kind::from_raw(0x02), Some(Kind::LongVault));
    assert_eq!(Kind::from_raw(0x10), Some(Kind::Climb));
    assert_eq!(Kind::from_raw(0x80), Some(Kind::Climb));
    assert_eq!(Kind::from_raw(0x100), None);
}

#[test]
fn a_vault_goes_over_and_lands_past_the_other_edge() {
    for (kind, thickness, seconds) in [(Kind::Vault, 0.1, 1.10), (Kind::LongVault, 1.4, 1.37)] {
        let edges = [line(kind, 1.), line(kind, 1. + thickness)];
        let vault = Vault::start(&edges, [0.5, 0., 0.], 0.3, open).unwrap();
        let (path, yaw, took) = run(vault);
        let end = path.last().unwrap();
        assert!((took - seconds).abs() < 0.03, "{kind:?} took {took}");
        assert!((end[2] - (1.6 + thickness)).abs() < 1e-4, "{end:?}");
        assert!((end[0] - 0.5).abs() < 1e-4 && end[1].abs() < 1e-4);
        assert!(yaw.abs() < 1e-4, "faces straight across");
        for feet in &path {
            if (1.0..=1. + thickness).contains(&feet[2]) {
                assert!(feet[1] > 0.99, "through the barrier at {feet:?}");
            }
        }
        for pair in path.windows(2) {
            let step = (0..3).map(|i| (pair[1][i] - pair[0][i]).abs());
            assert!(step.fold(0., f32::max) < 0.15, "a jump at {pair:?}");
        }
    }
}

#[test]
fn the_same_barrier_works_from_both_sides() {
    let edges = [line(Kind::Vault, 1.), line(Kind::Vault, 1.1)];
    let vault = Vault::start(&edges, [0., 0., 2.], PI, open).unwrap();
    let end = *run(vault).0.last().unwrap();
    assert!((end[2] - 0.4).abs() < 1e-4, "{end:?}");
}

#[test]
fn a_climb_ends_on_top() {
    let edges = [line(Kind::Climb, 1.)];
    let top = |_: [f32; 3], way: [f32; 3], _: f32| (way[1] < 0.).then_some(0.25);
    let vault = Vault::start(&edges, [0.; 3], 0., top).unwrap();
    let end = *run(vault).0.last().unwrap();
    assert!((end[1] - 1.05).abs() < 1e-4 && (end[2] - 1.6).abs() < 1e-4);
}

#[test]
fn a_landing_without_a_floor_is_left_to_a_fall() {
    let edges = [line(Kind::Vault, 1.)];
    let vault = Vault::start(&edges, [0., 0.2, 0.], 0., |_, _, _| None).unwrap();
    assert!((run(vault).0.last().unwrap()[1] - 0.2).abs() < 1e-6);
}

#[test]
fn an_edge_needs_reach_height_facing_and_room() {
    let edges = [line(Kind::Vault, 1.)];
    let starts = |feet, yaw| Vault::start(&edges, feet, yaw, open).is_some();
    assert!(starts([0.; 3], 0.) && starts([0.; 3], 1.));
    assert!(!starts([0., 0., -0.6], 0.), "too far");
    assert!(!starts([4., 0., 0.5], 0.), "past the end");
    assert!(!starts([0., 0.6, 0.], 0.), "too low");
    assert!(!starts([0., -0.6, 0.], 0.), "too high");
    assert!(!starts([0.; 3], FRAC_PI_2), "along it");
    assert!(!starts([0.; 3], PI), "away from it");
    let blocked = |_: [f32; 3], way: [f32; 3], _: f32| (way[1] == 0.).then_some(0.3);
    assert!(Vault::start(&edges, [0.; 3], 0., blocked).is_none());
}

#[test]
fn the_closest_edge_wins() {
    let mut low = line(Kind::Vault, 0.5);
    low.points.iter_mut().for_each(|point| point[1] = 0.6);
    let edges = [line(Kind::Climb, 1.), low];
    let end = *run(Vault::start(&edges, [0.; 3], 0., open).unwrap())
        .0
        .last()
        .unwrap();
    assert!((end[2] - 1.2).abs() < 1e-4, "{end:?}");
}
