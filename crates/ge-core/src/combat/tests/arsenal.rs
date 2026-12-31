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
    assert_eq!(holding(&guns), 2);
    assert!(guns.switching());
    assert_eq!(guns.step(PULL, DT), StepEvents::default());
    wait(&mut guns);
    assert!(guns.step(PULL, DT).fired);
    assert!(guns.step(PULL, DT) == StepEvents::default());
    guns.switch_next();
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
    assert!(guns.step(reload, DT).reload_started);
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
fn a_death_drops_everything_with_the_held_gun_first() {
    let mut guns = Arsenal::new(vec![gun(1, 0), gun(2, 0), gun(3, 0)]).unwrap();
    guns.switch_next();
    let keys: Vec<_> = guns
        .drop_all()
        .iter()
        .map(|gun| gun.id().inventory_key)
        .collect();
    assert_eq!(keys, [2, 3, 1]);
    assert!(guns.held().is_none());
}

#[test]
fn an_impossible_load_is_refused() {
    assert!(Arsenal::new(vec![gun(1, 0), gun(1, 0)]).is_err());
    assert!(Arsenal::new((1..=4).map(|key| gun(key, 0)).collect()).is_err());
}
