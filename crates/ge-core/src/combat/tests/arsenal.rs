use super::*;

const DT: f32 = 1. / 60.;
const PULL: Controls = Controls {
    fire_pressed: true,
    fire_held: true,
    reload_pressed: false,
};

fn gun(inventory_key: u32, attachments: u32) -> Gun {
    let id = GunId {
        inventory_key,
        attachments,
    };
    Gun::full(id, STAND_IN_PISTOL).unwrap()
}

fn holding(guns: &Arsenal) -> u32 {
    guns.held().unwrap().id().inventory_key
}

fn wait(guns: &mut Arsenal) {
    for _ in 0..60 {
        guns.step(Controls::default(), DT);
    }
}

#[test]
fn each_gun_keeps_its_own_ammunition_across_a_switch() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0)]).unwrap();
    assert!(guns.step(PULL, DT).fired);
    assert!(guns.switch_next());
    assert!(guns.switching());
    assert_eq!(guns.step(PULL, DT), StepEvents::default());
    assert_eq!(holding(&guns), 1, "still going away");
    wait(&mut guns);
    assert_eq!(holding(&guns), 2);
    assert!(guns.step(PULL, DT).fired);
    assert!(guns.step(PULL, DT) == StepEvents::default());
    guns.switch_next();
    wait(&mut guns);
    assert_eq!(holding(&guns), 1);
    assert_eq!(guns.held().unwrap().ammo().magazine, 6);
}

#[test]
fn a_switch_cancels_a_reload() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0)]).unwrap();
    guns.step(PULL, DT);
    let reload = Controls {
        reload_pressed: true,
        ..Controls::default()
    };
    assert!(guns.ready());
    assert!(guns.step(reload, DT).reload_started);
    assert!(!guns.ready());
    guns.switch_next();
    guns.switch_next();
    for _ in 0..600 {
        assert!(!guns.step(Controls::default(), DT).reload_finished);
    }
    assert_eq!(guns.held().unwrap().ammo().magazine, 6);
}

#[test]
fn one_gun_or_none_cannot_switch() {
    assert!(!Arsenal::new(vec![gun(1, 0)]).unwrap().switch_next());
    let mut empty = Arsenal::default();
    assert!(!empty.switch_next());
    assert_eq!(empty.step(PULL, DT), StepEvents::default());
}

#[test]
fn new_guns_are_taken_until_there_is_no_room_and_then_swapped() {
    let mut guns = Arsenal::default();
    for key in 1..=3 {
        assert_eq!(guns.pick_up(gun(key, 0)), Pickup::Added);
    }
    assert_eq!(holding(&guns), 1);
    guns.step(PULL, DT);
    let Pickup::NoRoom(fourth) = guns.pick_up(gun(4, 0)) else {
        panic!("a fourth gun was taken");
    };
    let dropped = guns.swap(fourth).unwrap();
    assert_eq!(
        (dropped.id().inventory_key, dropped.ammo().magazine),
        (1, 6)
    );
    assert_eq!((holding(&guns), guns.guns().len()), (4, MAX_GUNS));
}

#[test]
fn a_carried_gun_gives_its_ammunition_once() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0), gun(3, 0)]).unwrap();
    // A full reserve leaves the gun.
    assert!(matches!(
        guns.pick_up(gun(1, 0)),
        Pickup::Ammunition {
            rounds: 0,
            left: Some(_)
        }
    ));
    let ammo = |magazine, reserve| Ammo { magazine, reserve };
    let low = Gun::with_ammo(gun(1, 0).id(), STAND_IN_PISTOL, ammo(7, 0)).unwrap();
    let mut guns = Arsenal::new(vec![low.clone(), gun(2, 0), gun(3, 0)]).unwrap();
    assert_eq!(
        guns.pick_up(low.clone()),
        Pickup::Ammunition {
            rounds: 7,
            left: None
        }
    );
    // Other attachments: the rounds move, the empty gun stays.
    let id = gun(1, 1).id();
    let other = Gun::with_ammo(id, STAND_IN_PISTOL, ammo(3, 2)).unwrap();
    let Pickup::Ammunition {
        rounds: 5,
        left: Some(left),
    } = guns.pick_up(other)
    else {
        panic!("the rounds were not taken");
    };
    assert_eq!(left.ammo(), Ammo::default());
    assert_eq!(guns.held().unwrap().ammo(), ammo(7, 12));
    assert!(matches!(guns.pick_up(left), Pickup::NoRoom(_)));
}

#[test]
fn a_death_drops_only_the_gun_in_hand() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0), gun(3, 0)]).unwrap();
    guns.switch_next();
    wait(&mut guns);
    assert_eq!(guns.die().unwrap().id().inventory_key, 2);
    assert!(guns.guns().is_empty() && guns.held().is_none());
    assert_eq!(guns.die(), None);
}

#[test]
fn an_impossible_load_is_refused() {
    assert!(Arsenal::new(vec![gun(1, 0), gun(1, 0)]).is_err());
    assert!(Arsenal::new((1..=4).map(|key| gun(key, 0)).collect()).is_err());
}

#[test]
fn a_switch_takes_one_guns_lowering_and_the_others_raising() {
    let timed = |key, lower, raise| {
        let spec = WeaponSpec {
            handling: Handling {
                lower,
                raise,
                ..STAND_IN_PISTOL.handling
            },
            ..STAND_IN_PISTOL
        };
        Gun::full(gun(key, 0).id(), spec).unwrap()
    };
    let seconds = |guns: &mut Arsenal| {
        assert!(guns.switch_next());
        let mut frames = 0_u8;
        while guns.switching() {
            guns.step(Controls::default(), DT);
            frames += 1;
        }
        f32::from(frames) * DT
    };
    let mut guns = Arsenal::new(vec![timed(1, 0.6, 0.3), timed(2, 0.8, 1.)]).unwrap();
    assert!((seconds(&mut guns) - 1.6).abs() < 0.04);
    assert!((seconds(&mut guns) - 1.1).abs() < 0.04);
}

#[test]
fn another_press_while_lowering_only_changes_the_next_gun() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0), gun(3, 0)]).unwrap();
    guns.switch_next();
    guns.step(Controls::default(), DT);
    guns.switch_next();
    // 0.25 seconds down and 0.25 up, counted from the first press.
    for _ in 0..30 {
        guns.step(Controls::default(), DT);
    }
    assert_eq!((holding(&guns), guns.ready()), (3, true));
}

#[test]
fn a_gun_put_away_does_nothing_until_it_is_taken_out() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0)]).unwrap();
    guns.put_away();
    wait(&mut guns);
    assert!(!guns.ready() && !guns.switch_next());
    assert_eq!(guns.step(PULL, DT), StepEvents::default());
    guns.take_out();
    assert!(!guns.ready());
    wait(&mut guns);
    assert_eq!((holding(&guns), guns.ready()), (1, true));
}

#[test]
fn the_mode_button_goes_round_and_the_launcher_has_its_own_rounds() {
    let id = GunId {
        inventory_key: 1,
        attachments: 0,
    };
    let rifle = WeaponSpec {
        mode: FireMode::Automatic,
        ..STAND_IN_PISTOL
    };
    let launcher = WeaponSpec {
        magazine: 1,
        reserve: 2,
        ..STAND_IN_PISTOL
    };
    let gun = Gun::full(id, rifle)
        .unwrap()
        .with_modes([FireMode::Automatic, FireMode::Semi], Some(launcher))
        .unwrap();
    let mut guns = Arsenal::new(vec![gun]).unwrap();
    let now = |guns: &Arsenal| {
        let gun = guns.held().unwrap();
        (gun.spec().mode, gun.launching(), gun.ammo().magazine)
    };
    assert_eq!(now(&guns), (FireMode::Automatic, false, 7));
    assert!(guns.next_mode());
    assert_eq!(now(&guns), (FireMode::Semi, false, 7));
    assert!(guns.next_mode());
    assert_eq!(now(&guns), (FireMode::Semi, true, 1));
    let pull = Controls {
        fire_pressed: true,
        ..Controls::default()
    };
    assert!(guns.step(pull, 0.01).fired);
    assert!(!guns.next_mode(), "still firing");
    for _ in 0..300 {
        guns.step(Controls::default(), 0.01);
    }
    let left = guns.held().unwrap().ammo();
    assert_eq!((left.magazine, left.reserve), (1, 1), "reloads by itself");
    assert!(guns.next_mode());
    assert_eq!(now(&guns), (FireMode::Automatic, false, 7));
    guns.put_away();
    assert!(!guns.next_mode());
}

#[test]
fn a_gun_with_one_mode_ignores_the_button() {
    let id = GunId {
        inventory_key: 1,
        attachments: 0,
    };
    let gun = Gun::full(id, STAND_IN_PISTOL).unwrap();
    assert!(!Arsenal::new(vec![gun]).unwrap().next_mode());
}

#[test]
fn guns_can_be_taken_away_all_but_some() {
    let ids = |guns: &Arsenal| -> Vec<u32> {
        guns.guns()
            .iter()
            .map(|gun| gun.id().inventory_key)
            .collect()
    };
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0), gun(3, 0)]).unwrap();
    guns.keep_only(&[1, 2, 3]);
    assert!(guns.ready() && guns.guns().len() == 3);
    // The one in hand stays in hand.
    guns.switch_next();
    wait(&mut guns);
    guns.keep_only(&[2]);
    assert_eq!(ids(&guns), [2]);
    assert!(guns.ready());
    // The one in hand goes, in the middle of a switch to another that goes too.
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0), gun(3, 0)]).unwrap();
    guns.switch_next();
    guns.keep_only(&[3]);
    assert!(guns.switching());
    wait(&mut guns);
    assert_eq!(guns.held().unwrap().id().inventory_key, 3);
    guns.keep_only(&[]);
    assert!(guns.held().is_none() && !guns.switching());
}

#[test]
fn a_switch_and_a_reload_report_their_seconds() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0)]).unwrap();
    assert_eq!(
        (guns.switch_progress(), guns.reload_seconds()),
        (None, None)
    );
    assert!(guns.step(PULL, 0.).fired);
    let reload = Controls {
        reload_pressed: true,
        ..Controls::default()
    };
    guns.step(reload, 0.5);
    let done = guns.reload_seconds().unwrap();
    guns.step(Controls::default(), 0.25);
    assert_eq!(guns.reload_seconds(), Some(done + 0.25));
    // A switch ends the reload, then takes one gun down and the other up.
    guns.switch_next();
    assert_eq!(guns.reload_seconds(), None);
    assert_eq!(guns.switch_progress(), Some(SwitchProgress::Lowering(0.)));
    let half = STAND_IN_PISTOL.handling.lower / 2.;
    guns.step(Controls::default(), half);
    assert_eq!(guns.switch_progress(), Some(SwitchProgress::Lowering(half)));
    guns.step(Controls::default(), half);
    assert_eq!(holding(&guns), 2);
    assert_eq!(guns.switch_progress(), Some(SwitchProgress::Raising(0.)));
    guns.step(Controls::default(), STAND_IN_PISTOL.handling.raise);
    assert_eq!(guns.switch_progress(), None);
}
