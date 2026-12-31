use super::*;

#[test]
fn a_swing_is_live_in_its_middle_and_lands_once() {
    let mut melee = Melee::default();
    assert!(!melee.step(1.) && !melee.live());
    melee.start();
    assert!(melee.swinging() && !melee.live());
    assert!(!melee.step(0.25));
    assert!(melee.live());
    melee.land();
    assert!(!melee.live() && melee.swinging());
    assert!(melee.step(0.5));
    assert!(!melee.swinging());
    melee.start();
    melee.step(0.5);
    assert!(!melee.live(), "too late");
}

#[test]
fn only_a_player_close_and_in_front_is_reached() {
    let ahead = [0., 0., 1.];
    let reaches = |target| in_melee_reach([0.; 3], ahead, target);
    assert!(reaches([0., 0., 1.4]) && reaches([0.5, 1., 1.]));
    assert!(!reaches([0., 0., 1.6]), "too far");
    assert!(!reaches([1., 0., 0.2]), "to the side");
    assert!(!reaches([0., 0., -1.]), "behind");
    assert!(!reaches([0., 2., 0.5]), "a floor above");
    assert!(reaches([0.; 3]), "in the same place");
}
