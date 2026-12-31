use super::*;
use ge_core::combat::{Arsenal, Gun, GunId, STAND_IN_PISTOL};

const DT: f32 = 1. / 60.;
const HERE: PlayerPose = PlayerPose {
    position: [1., 0., 2.],
    yaw: 0.,
};
const FAR: PlayerPose = PlayerPose {
    position: [9., 0., 2.],
    yaw: 0.,
};

fn carrying(key: u32) -> LiveWeapon {
    let id = GunId {
        inventory_key: key,
        attachments: 0,
    };
    let mut weapon = LiveWeapon::default();
    weapon.equip(Arsenal::new(vec![Gun::full(id, STAND_IN_PISTOL).unwrap()]).unwrap());
    weapon
}

fn rest(device: ControlDevice) -> Option<(ControlDevice, Buttons)> {
    Some((device, Buttons::NONE))
}

fn key(weapon: &mut LiveWeapon) -> u32 {
    weapon.guns_mut().held().unwrap().id().inventory_key
}

#[test]
fn either_player_swaps_for_a_dead_players_gun_with_their_own_use_button() {
    for (slot, device, button, label) in [
        (0, ControlDevice::Remote, Buttons::A, "E"),
        (1, ControlDevice::Classic, Buttons::B, "A"),
        (1, ControlDevice::GameCube, Buttons::A, "A"),
    ] {
        let mut pickups = Pickups::default();
        let mut dead = carrying(7);
        pickups.died(1 - slot, &mut dead, HERE.position);
        assert!(!dead.armed());

        let mut own = carrying(8);
        pickups.step(slot, &mut own, Some(FAR), rest(device), DT);
        assert_eq!(pickups.note(slot), None);
        pickups.step(slot, &mut own, Some(HERE), rest(device), DT);
        assert_eq!(pickups.note(slot), Some(Note::Swap(label)));
        assert_eq!(pickups.note(1 - slot), None);

        pickups.step(slot, &mut own, Some(HERE), Some((device, button)), DT);
        assert_eq!(key(&mut own), 7);
        assert_eq!(pickups.note(slot), Some(Note::Swapped));
        // The old gun lies there, and holding the button does not swap back.
        for _ in 0..60 {
            own.step(slot, None, None, DT).unwrap();
            pickups.step(slot, &mut own, Some(HERE), Some((device, button)), DT);
        }
        assert_eq!(key(&mut own), 7);
        let evidence = pickups.evidence();
        assert_eq!((evidence.dropped, evidence.lying), (1, 1));
        assert_eq!((evidence.swaps[slot], evidence.swaps[1 - slot]), (1, 0));
    }
}

#[test]
fn the_same_gun_gives_its_rounds_once_to_whoever_comes_first() {
    let mut pickups = Pickups::default();
    let mut dead = carrying(7);
    pickups.died(0, &mut dead, HERE.position);
    let mut full = carrying(7);
    pickups.step(1, &mut full, Some(HERE), None, DT);
    assert_eq!(pickups.evidence().lying, 1, "a full reserve takes nothing");

    let mut short = LiveWeapon::default();
    let id = GunId {
        inventory_key: 7,
        attachments: 0,
    };
    let empty = Gun::with_ammo(id, STAND_IN_PISTOL, Default::default()).unwrap();
    short.equip(Arsenal::new(vec![empty]).unwrap());
    pickups.step(1, &mut short, Some(HERE), None, DT);
    assert!(short.ammo().unwrap().reserve > 0);
    assert_eq!(pickups.note(1), Some(Note::Ammunition));
    assert_eq!(pickups.evidence().ammunition, [0, 1]);
    assert_eq!(pickups.shown(&[]), [None; MAX_SHOWN]);
    pickups.step(1, &mut short, Some(FAR), None, NOTE_SECONDS);
    assert_eq!(pickups.note(1), None);
}

#[test]
fn a_dead_player_takes_nothing_and_a_new_match_starts_clean() {
    let mut pickups = Pickups::default();
    let mut weapon = carrying(7);
    pickups.died(0, &mut weapon, HERE.position);
    assert_eq!(pickups.shown(&[])[0], Some(HERE.position));
    let press = Some((ControlDevice::Remote, Buttons::A));
    pickups.step(0, &mut weapon, None, press, DT);
    assert!(!weapon.armed());
    pickups.clear();
    assert_eq!(pickups.evidence().lying, 0);
}

#[test]
fn a_view_can_show_every_gun_the_ground_holds() {
    let mut pickups = Pickups::default();
    for _ in 0..40 {
        pickups.died(0, &mut carrying(7), HERE.position);
    }
    assert_eq!(pickups.evidence().lying, MAX_SHOWN);
    assert!(pickups.shown(&[]).iter().all(Option::is_some));
}

#[test]
fn a_button_or_door_has_use_before_a_gun() {
    let mut pickups = Pickups::default();
    pickups.died(1, &mut carrying(7), HERE.position);
    let mut own = carrying(8);
    let press = Some((ControlDevice::Remote, Buttons::A));
    pickups.step(0, &mut own, Some(HERE), rest(ControlDevice::Remote), DT);
    pickups.placed(0, Taken::Nothing, Some(Offer::Open));
    pickups.step(0, &mut own, Some(HERE), press, DT);
    assert_eq!(key(&mut own), 8);
    assert_eq!(pickups.note(0), Some(Note::Offer("E", Offer::Open)));
    assert!(pickups.hands(0, &mut own).use_pressed, "the door gets it");
    assert!(pickups.offers_use(0), "and no vault starts from it");

    pickups.placed(0, Taken::Nothing, None);
    pickups.step(0, &mut own, Some(HERE), rest(ControlDevice::Remote), DT);
    assert_eq!(pickups.note(0), Some(Note::Swap("E")));
    pickups.step(0, &mut own, Some(HERE), press, DT);
    assert_eq!(key(&mut own), 7);
}

#[test]
fn a_spent_press_or_a_dead_players_press_does_nothing() {
    let device = ControlDevice::Remote;
    let press = Some((device, Buttons::A));
    let mut pickups = Pickups::default();
    pickups.died(1, &mut carrying(7), HERE.position);
    let mut own = carrying(8);
    pickups.step(0, &mut own, Some(HERE), rest(device), DT);
    assert!(pickups.pressing(0, press));
    pickups.spend(0, press);
    // Holding on is not a new press.
    for _ in 0..3 {
        pickups.step(0, &mut own, Some(HERE), press, DT);
        assert!(!pickups.pressing(0, press));
        assert!(!pickups.hands(0, &mut own).use_pressed);
    }
    assert_eq!(key(&mut own), 8);

    pickups.step(0, &mut own, None, rest(device), DT);
    pickups.step(0, &mut own, None, press, DT);
    assert!(!pickups.hands(0, &mut own).use_pressed);
}
