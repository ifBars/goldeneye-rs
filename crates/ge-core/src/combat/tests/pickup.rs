use crate::combat::{
    Ammo, Arsenal, Controls, DROPPED_REACH, Ground, Gun, GunId, MAX_GUNS, Reach, STAND_IN_PISTOL,
    Taken, random_fill, take_placed,
};

const HERE: [f32; 3] = [10., 2., -4.];
const FULL_RESERVE: u32 = STAND_IN_PISTOL.reserve;

const fn id(inventory_key: u32, attachments: u32) -> GunId {
    GunId {
        inventory_key,
        attachments,
    }
}

fn gun(key: u32, attachments: u32) -> Gun {
    let ammo = Ammo {
        magazine: 5,
        reserve: FULL_RESERVE - 10,
    };
    Gun::with_ammo(id(key, attachments), STAND_IN_PISTOL, ammo).unwrap()
}

fn carrying(keys: impl IntoIterator<Item = u32>) -> Arsenal {
    Arsenal::new(keys.into_iter().map(|key| gun(key, 0)).collect()).unwrap()
}

fn reach(use_pressed: bool) -> Reach {
    Reach {
        position: HERE,
        use_pressed,
    }
}

fn keys(arsenal: &Arsenal) -> Vec<u32> {
    let key = |gun: &Gun| gun.id().inventory_key;
    arsenal.guns().iter().map(key).collect()
}

fn settle(arsenal: &mut Arsenal) {
    // The old gun goes away, then the new one comes up.
    for _ in 0..2 {
        arsenal.step(Controls::default(), 10.);
    }
    assert!(!arsenal.switching());
}

#[test]
fn a_dropped_gun_waits_for_use_and_swaps_with_its_exact_contents() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(3, 6), HERE);
    let mut arsenal = carrying([1, 2]);
    // Room for a third gun does not grant it.
    let idle = ground.reach(&mut arsenal, reach(false));
    assert_eq!(idle, Taken::Prompt(id(3, 6)));
    let used = ground.reach(&mut arsenal, reach(true));
    assert_eq!(used, Taken::Swapped(id(3, 6)));
    assert_eq!(keys(&arsenal), [3, 2]);
    assert_eq!(arsenal.held().unwrap().ammo(), gun(3, 6).ammo());
    assert_eq!(ground.dropped().len(), 1);
    assert_eq!(ground.dropped()[0].gun, gun(1, 0));
    // The switch it started refuses the next one.
    assert_eq!(ground.reach(&mut arsenal, reach(true)), Taken::Nothing);
}

#[test]
fn a_carried_gun_takes_the_rounds_up_to_its_limit() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(1, 0), HERE);
    let mut arsenal = carrying([2, 1]);
    let taken = ground.reach(&mut arsenal, reach(false));
    assert_eq!(taken, Taken::Ammunition(id(1, 0)));
    assert_eq!(arsenal.guns()[1].ammo().reserve, FULL_RESERVE);
    assert!(ground.dropped().is_empty());

    // Nothing fits any more: it stays, without a prompt.
    ground.drop_gun(gun(1, 0), HERE);
    assert_eq!(ground.reach(&mut arsenal, reach(true)), Taken::Nothing);
    assert_eq!(ground.dropped().len(), 1);
}

#[test]
fn a_dropped_gun_with_other_attachments_stays_for_a_swap() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(1, 1), HERE);
    let mut arsenal = carrying([1]);
    let mut frame = |use_pressed| ground.reach(&mut arsenal, reach(use_pressed));
    assert_eq!(frame(false), Taken::Ammunition(id(1, 1)));
    assert_eq!(frame(false), Taken::Prompt(id(1, 1)));
    assert_eq!(frame(true), Taken::Swapped(id(1, 1)));
    assert_eq!(arsenal.held().unwrap().ammo(), Ammo::default());
}

#[test]
fn the_last_dropped_gun_in_reach_wins_and_the_edge_is_outside() {
    let at = |x: f32, y: f32| [HERE[0] + x, HERE[1] + y, HERE[2]];
    let mut ground = Ground::default();
    ground.drop_gun(gun(1, 0), at(0., 0.));
    ground.drop_gun(gun(2, 0), at(-1., 0.));
    let mut arsenal = Arsenal::default();
    let prompt = ground.reach(&mut arsenal, reach(false));
    assert_eq!(prompt, Taken::Prompt(id(2, 0)));

    let mut ground = Ground::default();
    ground.drop_gun(gun(3, 0), at(0., DROPPED_REACH));
    ground.drop_gun(gun(4, 0), at(f32::NAN, 0.));
    assert_eq!(ground.reach(&mut arsenal, reach(true)), Taken::Nothing);
}

#[test]
fn only_one_player_gets_a_gun() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(3, 0), HERE);
    let [mut first, mut second] = [Arsenal::default(), Arsenal::default()];
    let taken = ground.reach(&mut first, reach(true));
    assert_eq!(taken, Taken::Swapped(id(3, 0)));
    assert_eq!(ground.reach(&mut second, reach(true)), Taken::Nothing);
    assert_eq!((first.guns().len(), second.guns().len()), (1, 0));
}

#[test]
fn a_placed_gun_is_granted_until_three_are_carried() {
    let mut ground = Ground::default();
    let mut arsenal = Arsenal::default();
    for key in 1..=MAX_GUNS as u32 {
        let (taken, left) = take_placed(gun(key, 0), &mut arsenal, &mut ground, reach(false));
        assert_eq!((taken, left), (Taken::Added(id(key, 0)), None));
    }
    assert_eq!(
        arsenal.held().unwrap().id(),
        id(1, 0),
        "the hand is unchanged"
    );
    let (taken, left) = take_placed(gun(7, 0), &mut arsenal, &mut ground, reach(false));
    assert_eq!(taken, Taken::Prompt(id(7, 0)));
    let (taken, left) = take_placed(left.unwrap(), &mut arsenal, &mut ground, reach(true));
    assert_eq!((taken, left), (Taken::Swapped(id(7, 0)), None));
    assert_eq!(keys(&arsenal), [7, 2, 3]);
    assert_eq!(ground.dropped()[0].gun, gun(1, 0));
}

#[test]
fn a_placed_gun_gives_its_rounds_once() {
    let mut ground = Ground::default();
    let mut arsenal = carrying([1, 2, 3]);
    let mut frame = |gun| take_placed(gun, &mut arsenal, &mut ground, reach(false));
    // Different attachments: the rounds go, the gun stays.
    let (taken, left) = frame(gun(1, 1));
    assert_eq!(taken, Taken::Ammunition(id(1, 1)));
    let left = left.unwrap();
    assert_eq!(left.ammo(), Ammo::default());
    assert_eq!(frame(left).0, Taken::Prompt(id(1, 1)));
    // The same gun is used up, but only when it topped the player up.
    assert_eq!(frame(gun(2, 0)), (Taken::Ammunition(id(2, 0)), None));
    assert_eq!(frame(gun(2, 0)), (Taken::Nothing, Some(gun(2, 0))));
}

#[test]
fn nothing_is_picked_up_during_a_switch() {
    let mut ground = Ground::default();
    ground.drop_gun(gun(1, 0), HERE);
    let mut arsenal = carrying([1, 2]);
    arsenal.switch_next();
    assert_eq!(ground.reach(&mut arsenal, reach(true)), Taken::Nothing);
    let placed = take_placed(gun(3, 0), &mut arsenal, &mut ground, reach(true));
    assert_eq!(placed, (Taken::Nothing, Some(gun(3, 0))));
    settle(&mut arsenal);
    let taken = ground.reach(&mut arsenal, reach(false));
    assert_eq!(taken, Taken::Ammunition(id(1, 0)));
}

#[test]
fn a_death_drops_only_the_gun_in_hand() {
    let mut ground = Ground::default();
    let mut arsenal = carrying([1, 2]);
    arsenal.switch_next();
    settle(&mut arsenal);
    ground.drop_on_death(&mut arsenal, HERE);
    assert!(arsenal.guns().is_empty());
    assert_eq!(ground.dropped().len(), 1);
    assert_eq!(ground.dropped()[0].gun, gun(2, 0));
    ground.drop_on_death(&mut arsenal, HERE);
    assert_eq!(ground.dropped().len(), 1, "bare hands drop nothing");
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
        ground.drop_gun(gun(key, 0), HERE);
    }
    assert_eq!(ground.dropped().len(), 16);
    assert_eq!(ground.dropped()[0].gun, gun(24, 0), "the oldest went first");
}
