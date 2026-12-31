use crate::mission::trigger_handlers::range_use::{UsePoint, closes_behind, opens_for_enemy};
use std::f32::consts::{FRAC_PI_2, PI};

fn numeric(action: u32, reach: f32, switches: u32) -> [u32; 16] {
    let mut numeric = [0; 16];
    numeric[1] = action;
    numeric[2] = reach.to_bits();
    numeric[3] = switches;
    numeric
}

#[test]
fn a_button_needs_an_action_and_its_switch() {
    let read = |numeric| UsePoint::button(&numeric, [0.; 3], 0.);
    assert!(read(numeric(0x4107_0000, 1., 0x4)).is_none());
    assert!(read(numeric(0x4107_007f, 1., 0x4)).is_none());
    assert!(read(numeric(0x4107_0001, 1., 0x104)).is_none());
    let point = read(numeric(0x4107_0001, 1., 0x4)).unwrap();
    assert!(point.messages && !point.event);
    let point = read(numeric(0x4107_0001, 1., 0x210)).unwrap();
    assert!(!point.messages && point.event);
    assert!(UsePoint::door(&numeric(0, 2.5, 0x4), [0.; 3], 0.).is_some());
}

#[test]
fn reach_is_measured_from_the_feet() {
    let point = UsePoint::button(&numeric(1, 1.5, 4), [0., 1., 0.], 0.).unwrap();
    assert_eq!(point.offered([0., 1., 1.5], 2.), Some(1.5));
    assert_eq!(point.offered([0., 1., 1.6], 2.), None);
    assert_eq!(point.offered([0., -1., 0.], 2.), None, "height counts");
    assert_eq!(point.offered([f32::NAN, 1., 0.], 0.), None);
    let bare = UsePoint::button(&numeric(1, 1., 4), [0.; 3], 0.).unwrap();
    assert_eq!(bare.offered([1., 0., 0.], 0.), Some(1.));
    assert_eq!(bare.offered([1.1, 0., 0.], 0.), None);
}

#[test]
fn a_facing_button_wants_the_player_behind_it_and_looking_along_it() {
    // It looks along +x.
    let point = UsePoint::button(&numeric(1, 2., 0x204), [5., 0., 0.], FRAC_PI_2).unwrap();
    assert_eq!(point.offered([4., 0., 0.], FRAC_PI_2), Some(1.));
    assert_eq!(point.offered([4., 0., 0.], FRAC_PI_2 - 1.5), Some(1.));
    assert_eq!(point.offered([4., 0., 0.], FRAC_PI_2 + 1.6), None);
    assert_eq!(point.offered([6., 0., 0.], FRAC_PI_2), None);
    assert!(point.behind([4., 0., 0.]) && !point.behind([6., 0., 0.]));
    // Angles wrap.
    let back = UsePoint::button(&numeric(1, 2., 0x204), [0.; 3], PI).unwrap();
    assert_eq!(back.offered([0., 0., 1.], -PI), Some(1.));
}

#[test]
fn a_door_closes_behind_the_player_at_its_distance() {
    let mut numeric = numeric(0, 1., 0);
    numeric[5] = 3f32.to_bits();
    assert!(!closes_behind(&numeric, [0.; 3], [2.9, 0., 0.]));
    assert!(closes_behind(&numeric, [0.; 3], [0., 0., 3.]));
}

#[test]
fn some_doors_open_for_enemies_and_not_for_a_press() {
    let mut numeric = numeric(0, 1., 0);
    assert!(UsePoint::door(&numeric, [0.; 3], 0.).is_none());
    assert!(!opens_for_enemy(&numeric, [0.; 3], [0.; 3]));
    numeric[6] = 0xc;
    assert!(opens_for_enemy(&numeric, [0.; 3], [1., 0., 0.]));
    assert!(!opens_for_enemy(&numeric, [0.; 3], [1.1, 0., 0.]));
}
