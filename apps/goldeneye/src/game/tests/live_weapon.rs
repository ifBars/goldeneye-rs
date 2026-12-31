use super::*;
use ge_core::combat::{GunId, Pellets, STAND_IN_PISTOL, WeaponSpec};

const DT: f32 = 1. / 60.;
const FIRE: Option<(ControlDevice, Buttons)> = Some((ControlDevice::Remote, Buttons::B));
const REST: Option<(ControlDevice, Buttons)> = Some((ControlDevice::Remote, Buttons::NONE));

fn view(aim: Option<AimPoint>) -> Option<View> {
    let camera = CameraSnapshot::developer_probe(&[1., 1.5, 2., 1., 1.5, 12., 55.])
        .unwrap()
        .unwrap();
    Some(View {
        camera,
        aim,
        aspect: 1.,
    })
}

fn centred() -> Option<View> {
    view(Some(AimPoint::Angles([0.; 2])))
}

fn stance(steady: bool, push: f32) -> Stance {
    Stance {
        steady,
        push,
        crouched: false,
    }
}

fn gun(inventory_key: u32, magazine: u32) -> Gun {
    let id = GunId {
        inventory_key,
        attachments: 0,
    };
    let spec = WeaponSpec {
        magazine,
        ..STAND_IN_PISTOL
    };
    Gun::full(id, spec).unwrap()
}

fn armed() -> LiveWeapon {
    let mut weapon = LiveWeapon::default();
    weapon.equip(Arsenal::new(vec![gun(1, STAND_IN_PISTOL.magazine)]).unwrap());
    // One frame at rest, so the next press is fresh.
    assert!(weapon.step(0, REST, centred(), DT).unwrap().is_none());
    weapon
}

#[test]
fn a_shot_leaves_the_eye_through_the_aim_point() {
    let shot = armed().step(1, FIRE, centred(), DT).unwrap().unwrap();
    assert_eq!((shot.shooter, shot.origin), (1, [1., 1.5, 2.]));
    assert!(shot.direction[2] > 0.999, "{shot:?}");
    let aside = view(Some(AimPoint::Screen([0.25, 0.5])));
    let shot = armed().step(0, FIRE, aside, DT).unwrap().unwrap();
    assert!(shot.direction[0].abs() > 0.1, "{shot:?}");
}

#[test]
fn a_button_held_from_before_does_not_fire() {
    let mut weapon = LiveWeapon::default();
    weapon.equip(Arsenal::new(vec![gun(1, STAND_IN_PISTOL.magazine)]).unwrap());
    for _ in 0..30 {
        assert!(weapon.step(0, FIRE, centred(), DT).unwrap().is_none());
    }
    // The same after frames without input, such as a pause.
    weapon.step(0, REST, centred(), DT).unwrap();
    weapon.step(0, None, centred(), DT).unwrap();
    assert!(weapon.step(0, FIRE, centred(), DT).unwrap().is_none());
    weapon.step(0, REST, centred(), DT).unwrap();
    assert!(weapon.step(0, FIRE, centred(), DT).unwrap().is_some());
}

#[test]
fn a_press_on_another_device_counts() {
    let mut weapon = armed();
    // The pad's bottom face button is the same bit as a mouse click.
    let pad = Some((ControlDevice::Classic, Buttons::B));
    assert!(weapon.step(0, pad, centred(), DT).unwrap().is_none());
    assert!(weapon.step(0, FIRE, centred(), DT).unwrap().is_some());
}

#[test]
fn nothing_fires_unarmed_or_with_the_pointer_off_the_screen() {
    let mut unarmed = LiveWeapon::default();
    unarmed.step(0, REST, centred(), DT).unwrap();
    assert!(unarmed.step(0, FIRE, centred(), DT).unwrap().is_none());
    assert_eq!(unarmed.ammo(), None);
    for away in [None, view(None)] {
        let mut weapon = armed();
        assert!(weapon.step(0, FIRE, away, DT).unwrap().is_none());
        assert_eq!(weapon.ammo().unwrap().magazine, STAND_IN_PISTOL.magazine);
    }
}

#[test]
fn every_layout_fires_and_reloads() {
    for (device, fire, reload) in [
        (ControlDevice::Remote, Buttons::B, Buttons::MINUS),
        (ControlDevice::Classic, Buttons::ZR, Buttons::TWO_Y),
        (ControlDevice::GameCube, Buttons::R, Buttons::B),
    ] {
        let mut weapon = armed();
        let mut press = |button| {
            weapon
                .step(0, Some((device, Buttons::NONE)), centred(), DT)
                .unwrap();
            weapon
                .step(0, Some((device, button)), centred(), DT)
                .unwrap()
        };
        assert!(press(fire).is_some(), "{device:?}");
        assert!(press(reload).is_none());
        assert_eq!(weapon.evidence().reloads, 1, "{device:?}");
    }
}

#[test]
fn impacts_are_counted_marked_and_fade() {
    let mut weapon = armed();
    let shot = weapon.step(0, FIRE, centred(), DT).unwrap().unwrap();
    let body = Body {
        feet: [1., 0., 12.],
        ..ge_core::combat::STAND_IN_BODY
    };
    let end = weapon.land(&shot, Ok(Some(20.)), &[(1, body)]);
    assert!(matches!(end, ShotEnd::Player(hit) if hit.target == 1));
    assert!(matches!(
        weapon.land(&shot, Ok(Some(5.)), &[(1, body)]),
        ShotEnd::World { .. }
    ));
    let failed = weapon.land(&shot, Err(anyhow::anyhow!("authored failure")), &[]);
    assert_eq!(failed, ShotEnd::Miss);
    let evidence = weapon.evidence();
    assert_eq!(
        (
            evidence.shots,
            evidence.player_hits,
            evidence.world_hits,
            evidence.misses,
            evidence.level_query_failures
        ),
        (1, 1, 1, 0, 1)
    );
    assert_eq!(weapon.impacts().points().count(), 2);
    weapon.step(0, REST, centred(), 1.).unwrap();
    assert_eq!(weapon.impacts().points().count(), 0);
}

#[test]
fn every_layout_switches_guns_once_per_press() {
    for (device, button) in [
        (ControlDevice::Remote, Buttons::ONE_X),
        (ControlDevice::Remote, Buttons::DPAD_DOWN),
        (ControlDevice::Classic, Buttons::ONE_X),
        (ControlDevice::Classic, Buttons::DPAD_RIGHT),
        (ControlDevice::GameCube, Buttons::DPAD_RIGHT),
    ] {
        let mut weapon = LiveWeapon::default();
        weapon.equip(Arsenal::new(vec![gun(1, 5), gun(2, 9)]).unwrap());
        let mut magazine_after = |buttons| {
            for _ in 0..60 {
                weapon
                    .step(0, Some((device, buttons)), centred(), DT)
                    .unwrap();
            }
            weapon.ammo().unwrap().magazine
        };
        assert_eq!(magazine_after(Buttons::NONE), 5);
        assert_eq!(magazine_after(button), 9, "{device:?}");
        assert_eq!(magazine_after(button), 9, "held");
        magazine_after(Buttons::NONE);
        assert_eq!(magazine_after(button), 5);
    }
}

#[test]
fn every_layout_aims_while_the_button_is_held_and_the_gun_is_ready() {
    for (device, button, reload) in [
        (ControlDevice::Remote, Buttons::Z, Buttons::MINUS),
        (ControlDevice::Classic, Buttons::ZL, Buttons::TWO_Y),
        (ControlDevice::GameCube, Buttons::L, Buttons::B),
    ] {
        let mut weapon = armed();
        let mut frames = |buttons, steady, count: usize| {
            for _ in 0..count {
                let held = Some((device, buttons));
                weapon.step(0, held, centred(), DT).unwrap();
                weapon.aim(held, stance(steady, 0.), DT);
            }
            weapon.raised()
        };
        assert_eq!(frames(Buttons::NONE, true, 1), Raised::default());
        let aimed = frames(button, true, 30);
        assert!(aimed.aiming && aimed.zoom < 0.8, "{device:?} {aimed:?}");
        assert_eq!(frames(button, false, 30), Raised::default(), "falling");
        assert!(frames(button, true, 1).aiming);
        assert!(!frames(Buttons::NONE, true, 1).aiming);
        // A shot makes room for a reload, which lowers the gun.
        let fire = super::buttons(device).0;
        frames(fire, true, 1);
        frames(Buttons::NONE, true, 30);
        assert!(!frames(button | reload, true, 1).aiming, "{device:?}");
    }
}

#[test]
fn accuracy_drops_with_a_shot_a_run_or_a_fall() {
    let after = |buttons, steady, push| {
        let mut weapon = armed();
        let held = Some((ControlDevice::Remote, buttons));
        weapon.step(0, held, centred(), DT).unwrap();
        weapon.aim(held, stance(steady, push), DT);
        weapon.accuracy().unwrap()
    };
    let rest = after(Buttons::NONE, true, 0.);
    assert_eq!(rest, STAND_IN_PISTOL.hip.still);
    assert!(after(Buttons::B, true, 0.) < rest);
    assert!(after(Buttons::NONE, true, 1.) < rest);
    assert!(after(Buttons::NONE, false, 0.) < rest);
    assert!(after(Buttons::Z, true, 0.) > rest);
    assert_eq!(LiveWeapon::default().accuracy(), None);
}

#[test]
fn shots_spread_while_running_and_go_straight_at_rest() {
    let shoot = |push| {
        let mut weapon = armed();
        for _ in 0..60 {
            weapon.step(0, REST, centred(), DT).unwrap();
            weapon.aim(REST, stance(true, push), DT);
        }
        weapon.step(0, FIRE, centred(), DT).unwrap().unwrap()
    };
    let aim = armed().step(0, FIRE, centred(), DT).unwrap().unwrap();
    assert_eq!(shoot(0.).direction, aim.direction);
    assert_ne!(shoot(1.).direction, aim.direction);
}

#[test]
fn draws_cover_the_range_and_differ_between_players() {
    let shots = (0..1000).map(|shot| draws(0, shot)).collect::<Vec<_>>();
    for axis in 0..2 {
        let mean = shots.iter().map(|draw| draw[axis]).sum::<f32>() / 1000.;
        assert!((mean - 0.5).abs() < 0.05, "{mean}");
        assert!(shots.iter().all(|draw| (0. ..1.).contains(&draw[axis])));
    }
    assert_ne!(draws(0, 1), draws(1, 1));
}

#[test]
fn the_press_that_ends_a_pause_does_not_fire() {
    let mut weapon = armed();
    weapon.forget_presses();
    assert!(weapon.step(0, FIRE, centred(), DT).unwrap().is_none());
    weapon.step(0, REST, centred(), DT).unwrap();
    assert!(weapon.step(0, FIRE, centred(), DT).unwrap().is_some());
}

#[test]
fn a_grenade_puts_the_gun_away_until_it_has_been_thrown() {
    for (device, button) in [
        (ControlDevice::Remote, Buttons::PLUS),
        (ControlDevice::Classic, Buttons::R),
        (ControlDevice::GameCube, Buttons::TWO_Y),
    ] {
        let mut weapon = armed();
        let (fire, _) = super::buttons(device);
        let mut hold = |buttons, seconds: f32| {
            let mut tosses = Vec::new();
            let mut shots = 0;
            for _ in 0..(seconds / DT).round() as usize {
                let shot = weapon.step(0, Some((device, buttons)), centred(), DT);
                shots += usize::from(shot.unwrap().is_some());
                tosses.extend(weapon.toss);
            }
            (tosses, shots, weapon.grenades.count())
        };
        hold(Buttons::NONE, DT);
        let (tosses, shots, _) = hold(button.union(fire), 1.);
        assert_eq!((tosses, shots), (vec![Toss::Started], 0), "{device:?}");
        let (tosses, _, left) = hold(Buttons::NONE, 1.5);
        assert!(matches!(tosses[..], [Toss::Thrown { .. }, Toss::Finished]));
        assert_eq!(left, SPAWN_GRENADES - 1);
        assert_eq!(hold(fire, DT).1, 1);
    }
}

#[test]
fn a_melee_blocks_the_trigger_and_lands_once() {
    for (device, button) in [
        (ControlDevice::Remote, Buttons::DPAD_LEFT),
        (ControlDevice::Classic, Buttons::L),
        (ControlDevice::GameCube, Buttons::ZR.union(Buttons::B)),
    ] {
        let mut weapon = armed();
        let mut shots = 0;
        let mut live = 0;
        let fire = super::buttons(device).0;
        for frame in 0..60 {
            let buttons = match frame {
                0 => Buttons::NONE,
                1..10 => button,
                _ if frame % 2 == 0 => fire,
                _ => Buttons::NONE,
            };
            let held = Some((device, buttons));
            let shot = weapon.step(0, held, centred(), DT).unwrap();
            // 0.7 seconds after the press.
            if (frame as f32) * DT < 0.7 {
                assert!(shot.is_none(), "{device:?} fired in frame {frame}");
            }
            shots += usize::from(shot.is_some());
            if weapon.melee_live() {
                live += 1;
                weapon.land_melee();
            }
        }
        assert_eq!(live, 1, "{device:?}");
        assert!(shots > 0, "{device:?}");
    }
}

#[test]
fn a_shell_sends_one_pellet_in_each_frame() {
    let spec = WeaponSpec {
        pellets: Pellets {
            count: 5,
            cone: 0.1,
        },
        ..STAND_IN_PISTOL
    };
    let id = GunId {
        inventory_key: 1,
        attachments: 0,
    };
    let mut weapon = LiveWeapon::default();
    weapon.equip(Arsenal::new(vec![Gun::full(id, spec).unwrap()]).unwrap());
    weapon.step(0, REST, centred(), DT).unwrap();
    let pellets: Vec<_> = (0..10)
        .map(|frame| {
            let held = if frame == 0 { FIRE } else { REST };
            weapon.step(0, held, centred(), DT).unwrap()
        })
        .collect();
    assert!(pellets[..5].iter().all(Option::is_some));
    assert!(pellets[5..].iter().all(Option::is_none));
    let ways: Vec<_> = pellets
        .iter()
        .flatten()
        .map(|shot| shot.direction)
        .collect();
    assert!(ways.windows(2).all(|pair| pair[0] != pair[1]));
    assert_eq!(weapon.evidence().shots, 1);
    assert_eq!(
        weapon.ammo().unwrap().magazine,
        STAND_IN_PISTOL.magazine - 1
    );
}
