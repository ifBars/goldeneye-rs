use crate::combat::{
    Ammo, Class, DROPPED_REACH, Ground, Gun, Loadout, MAX_GUNS, Reach, Taken, UNLIMITED,
    random_fill, take_placed,
};

const HERE: [f32; 3] = [10., 2., -4.];

fn gun(key: u32) -> Gun {
    Gun {
        key,
        class: Class::Gun,
        attachments: 0,
        ammo: Ammo {
            magazine: 5,
            reserve: 20,
        },
        launcher: 0,
        reserve_limit: 40,
    }
}

fn gadget() -> Gun {
    Gun {
        class: Class::Other,
        ..gun(99)
    }
}

fn reach(use_pressed: bool) -> Reach {
    Reach {
        position: HERE,
        use_pressed,
        allowed: true,
    }
}

fn keys(loadout: &Loadout) -> Vec<u32> {
    loadout.guns().iter().map(|gun| gun.key).collect()
}

#[test]
fn a_dropped_gun_waits_for_use_and_swaps_with_its_exact_contents() {
    let mut ground = Ground::default();
    let dropped = Gun {
        attachments: 6,
        launcher: 2,
        ..gun(3)
    };
    ground.drop_gun(dropped, HERE);
    let mut loadout = Loadout::new(vec![gun(1), gun(2)]);
    // A free slot does not grant it.
    assert_eq!(
        ground.reach(&mut loadout, reach(false)),
        Taken::Prompt { key: 3 }
    );
    assert_eq!(
        ground.reach(&mut loadout, reach(true)),
        Taken::Swapped { key: 3 }
    );
    assert_eq!(keys(&loadout), [3, 2]);
    assert_eq!(loadout.current(), Some(&dropped));
    assert_eq!(ground.dropped().len(), 1);
    assert_eq!(ground.dropped()[0].gun, gun(1));
}

#[test]
fn a_gun_already_owned_gives_its_rounds_up_to_the_limit() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(1), HERE);
    let mut loadout = Loadout::new(vec![gun(2), gun(1)]);
    assert_eq!(
        ground.reach(&mut loadout, reach(false)),
        Taken::Ammo { key: 1 }
    );
    assert_eq!(loadout.guns()[1].ammo.reserve, 40, "25 offered, 20 fit");
    assert!(ground.dropped().is_empty());

    // Nothing fits any more: it stays, without a prompt.
    ground.drop_gun(gun(1), HERE);
    assert_eq!(ground.reach(&mut loadout, reach(true)), Taken::Nothing);
    assert_eq!(ground.dropped().len(), 1);
}

#[test]
fn a_dropped_gun_with_other_attachments_stays_for_a_swap() {
    let mut ground = Ground::default();
    ground.drop_gun(
        Gun {
            attachments: 1,
            ..gun(1)
        },
        HERE,
    );
    let mut loadout = Loadout::new(vec![gun(1)]);
    assert_eq!(
        ground.reach(&mut loadout, reach(false)),
        Taken::Ammo { key: 1 }
    );
    assert_eq!(
        ground.reach(&mut loadout, reach(false)),
        Taken::Prompt { key: 1 }
    );
    assert_eq!(
        ground.reach(&mut loadout, reach(true)),
        Taken::Swapped { key: 1 }
    );
    assert_eq!(loadout.current().unwrap().attachments, 1);
}

#[test]
fn the_nearest_gun_in_reach_wins_and_the_edge_is_outside() {
    let mut ground = Ground::default();
    let at = |x: f32, y: f32| [HERE[0] + x, HERE[1] + y, HERE[2]];
    ground.drop_gun(gun(1), at(1., 0.));
    ground.drop_gun(gun(2), at(-0.5, 0.));
    ground.drop_gun(gun(3), at(0., DROPPED_REACH));
    let mut loadout = Loadout::default();
    assert_eq!(
        ground.reach(&mut loadout, reach(false)),
        Taken::Prompt { key: 2 }
    );
    let mut ground = Ground::default();
    ground.drop_gun(gun(3), at(0., DROPPED_REACH));
    ground.drop_gun(gun(4), at(f32::NAN, 0.));
    assert_eq!(ground.reach(&mut loadout, reach(true)), Taken::Nothing);
}

#[test]
fn only_one_player_gets_a_gun() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(3), HERE);
    let mut first = Loadout::default();
    let mut second = Loadout::default();
    assert_eq!(
        ground.reach(&mut first, reach(true)),
        Taken::Swapped { key: 3 }
    );
    assert_eq!(ground.reach(&mut second, reach(true)), Taken::Nothing);
    assert_eq!((first.guns().len(), second.guns().len()), (1, 0));
}

#[test]
fn a_gadget_in_hand_gives_up_the_next_real_gun() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(3), HERE);
    let mut loadout = Loadout::new(vec![gadget(), gun(1), gun(2)]);
    ground.reach(&mut loadout, reach(true));
    assert_eq!(keys(&loadout), [99, 3, 2]);
    assert_eq!(loadout.current().unwrap().key, 3);
    assert_eq!(ground.dropped()[0].gun.key, 1);
}

#[test]
fn a_placed_gun_is_granted_until_three_are_carried() {
    let mut ground = Ground::default();
    let mut loadout = Loadout::new(vec![gadget()]);
    for key in 1..=MAX_GUNS as u32 {
        assert_eq!(
            take_placed(&mut gun(key), &mut loadout, &mut ground, reach(false)),
            (Taken::Gun { key }, true)
        );
    }
    assert_eq!(loadout.current().unwrap().key, 99, "the hand is unchanged");
    let mut placed = gun(7);
    assert_eq!(
        take_placed(&mut placed, &mut loadout, &mut ground, reach(false)),
        (Taken::Prompt { key: 7 }, false)
    );
    assert_eq!(
        take_placed(&mut placed, &mut loadout, &mut ground, reach(true)),
        (Taken::Swapped { key: 7 }, true)
    );
    assert_eq!(keys(&loadout), [99, 7, 2, 3]);
    assert_eq!(ground.dropped()[0].gun.key, 1);
}

#[test]
fn a_placed_gun_gives_its_rounds_once() {
    let mut ground = Ground::default();
    let mut loadout = Loadout::new(vec![gun(1), gun(2), gun(3)]);
    let mut placed = Gun {
        attachments: 1,
        ..gun(1)
    };
    // Different attachments: the rounds go, the gun stays.
    assert_eq!(
        take_placed(&mut placed, &mut loadout, &mut ground, reach(false)),
        (Taken::Ammo { key: 1 }, false)
    );
    assert_eq!((placed.ammo.magazine, placed.ammo.reserve), (0, 0));
    assert_eq!(
        take_placed(&mut placed, &mut loadout, &mut ground, reach(false)),
        (Taken::Prompt { key: 1 }, false)
    );
    // The same gun is used up, but only when it topped the player up.
    let mut same = gun(2);
    assert_eq!(
        take_placed(&mut same, &mut loadout, &mut ground, reach(false)),
        (Taken::Ammo { key: 2 }, true)
    );
    assert_eq!(
        take_placed(&mut gun(2), &mut loadout, &mut ground, reach(false)),
        (Taken::Nothing, false)
    );
}

#[test]
fn a_refused_pickup_changes_nothing() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(1), HERE);
    let mut loadout = Loadout::new(vec![gun(1)]);
    let refused = Reach {
        allowed: false,
        ..reach(true)
    };
    assert_eq!(ground.reach(&mut loadout, refused), Taken::Nothing);
    assert_eq!(
        take_placed(&mut gun(2), &mut loadout, &mut ground, refused),
        (Taken::Nothing, false)
    );
    assert_eq!(loadout, Loadout::new(vec![gun(1)]));
}

#[test]
fn unlimited_ammunition_stays_unlimited() {
    let mut ground = Ground::default();
    let mut unlimited = gun(1);
    unlimited.ammo.reserve = UNLIMITED;
    ground.drop_gun(unlimited, HERE);
    let mut loadout = Loadout::new(vec![gun(1)]);
    ground.reach(&mut loadout, reach(false));
    assert_eq!(loadout.guns()[0].ammo.reserve, UNLIMITED);
    ground.drop_gun(gun(1), HERE);
    assert_eq!(ground.reach(&mut loadout, reach(false)), Taken::Nothing);
    assert_eq!(loadout.guns()[0].ammo.reserve, UNLIMITED);
}

#[test]
fn a_random_fill_stays_inside_the_weapon_rows_share() {
    let share = [0.25, 0.5];
    let low = random_fill(16, 184, share, [0., 0.]);
    let high = random_fill(16, 184, share, [1., 1.]);
    assert_eq!((low.magazine, low.reserve), (4, 46));
    assert_eq!((high.magazine, high.reserve), (8, 92));
    // A tiny total never makes the reserve negative.
    assert_eq!(random_fill(16, 0, [0., 0.], [1., 0.]).reserve, 0);
}

#[test]
fn the_ground_holds_a_bounded_number_of_guns() {
    let mut ground = Ground::default();
    for key in 0..40 {
        ground.drop_gun(gun(key), HERE);
    }
    assert_eq!(ground.dropped().len(), 32);
    assert_eq!(ground.dropped()[0].gun.key, 8, "the oldest went first");
}
