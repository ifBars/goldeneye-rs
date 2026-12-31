use super::*;
use ge_assets::weapon_metadata::Damage;

/// Authored numbers, not a row from the game.
fn row() -> CombatRow {
    let damage = |near| Damage {
        near,
        near_distance: 5.,
        far_distance: 25.,
        far: 10.,
    };
    let accuracy = AccuracyRow {
        still: 80.,
        moving: 60.,
        kick: 30.,
        recovery_seconds: 0.5,
        settle_seconds: 0.25,
    };
    CombatRow {
        inventory_key: 1,
        magazine: 8,
        reserve_magazines: 3,
        rounds_per_second: 4.,
        projectile_speed: 50.,
        projectile_life: 2.,
        modes_raw: [0x4b10_0003, u32::MAX, u32::MAX, u32::MAX],
        single_player: damage(70.),
        multiplayer: damage(40.),
        multiplayer_hip: accuracy,
        multiplayer_aimed: AccuracyRow {
            still: 100.,
            ..accuracy
        },
        multiplayer_crouched_accuracy: 1.1,
        multiplayer_aimed_view: 28.,
        reserve_key: 0,
        magazine_key: 0,
    }
}

#[test]
fn a_row_becomes_a_weapon_with_its_multiplayer_numbers() {
    let spec = spec(&row(), HANDLING).unwrap();
    assert_eq!((spec.magazine, spec.reserve), (8, 24));
    assert_eq!((spec.shot_interval, spec.range), (0.25, 100.));
    assert_eq!(spec.mode, FireMode::Burst(3));
    assert_eq!(spec.aimed_view, 28.);
    assert_eq!((spec.hip.still, spec.aimed.still), (0.8, 1.));
    assert_eq!((spec.hip.moving, spec.hip.kick), (0.6, 0.3));
    assert_eq!(
        (spec.hip.recovery_seconds, spec.hip.settle_seconds),
        (0.5, 0.25)
    );
    assert!((spec.damage.at(0.) - 0.4).abs() < 1e-6);
    assert!((spec.damage.at(30.) - 0.1).abs() < 1e-6);
    assert!(ge_core::combat::Weapon::new(spec).is_ok());
}

#[test]
fn rows_without_a_usable_trigger_are_refused() {
    for bad in [
        CombatRow {
            rounds_per_second: 0.,
            ..row()
        },
        CombatRow {
            modes_raw: [u32::MAX; 4],
            ..row()
        },
        CombatRow {
            modes_raw: [0x4b10_0005; 4],
            ..row()
        },
    ] {
        assert!(spec(&bad, HANDLING).is_err());
    }
}

#[test]
fn a_loadout_grants_the_main_gun_first_and_keeps_its_attachment() {
    let gun = |row_key, attachment_flags| LoadoutGun {
        row_key,
        attachment_flags,
    };
    let loadout = Loadout {
        label: 0,
        main: gun(20, 0x10),
        sidearm: Some(gun(10, 0)),
    };
    let find = |key: u32| {
        Ok((key != 0).then(|| CombatRow {
            inventory_key: key + 1,
            ..row()
        }))
    };
    let handling = |id: GunId| Handling {
        raise: if id.inventory_key == 21 { 0.7 } else { 0.4 },
        ..HANDLING
    };
    let guns = arsenal(loadout, find, handling).unwrap();
    let raises = guns.guns().iter().map(|gun| gun.spec().handling.raise);
    assert_eq!(raises.collect::<Vec<_>>(), [0.7, 0.4]);
    let id = |inventory_key, attachments| GunId {
        inventory_key,
        attachments,
    };
    let ids: Vec<_> = guns.guns().iter().map(Gun::id).collect();
    assert_eq!(ids, [id(21, 0x10), id(11, 0)]);
    assert_eq!(guns.held().unwrap().id(), id(21, 0x10));
    let missing = Loadout {
        label: 0,
        main: gun(0, 0),
        sidearm: None,
    };
    assert!(arsenal(missing, find, handling).is_err());
}

#[test]
fn a_loadout_is_offered_only_when_all_its_guns_play_right() {
    let gun = |row_key, attachment_flags| LoadoutGun {
        row_key,
        attachment_flags,
    };
    let loadout = |main, sidearm| Loadout {
        label: 0,
        main,
        sidearm,
    };
    let (sigmus, wolfe) = (gun(0x4b00_002f, 0), gun(0x4b00_001e, 0));
    assert!(offered(&loadout(sigmus, Some(wolfe))));
    assert!(offered(&loadout(sigmus, None)));
    assert!(offered(&loadout(gun(0x4b00_0010, 0x10), Some(wolfe))));
    assert!(!offered(&loadout(gun(0x4b00_002f, 0x100), Some(wolfe))));
    assert!(!offered(&loadout(sigmus, Some(gun(0x4b00_ffff, 0)))));
}

#[test]
fn silenced_guns_stay_off_the_radar() {
    let gun = |inventory_key, attachments| {
        silenced(GunId {
            inventory_key,
            attachments,
        })
    };
    assert!(gun(0x4b00_0022, 0) && gun(0x4b00_0048, 0));
    assert!(gun(0x4b00_0009, 0x18));
    assert!(!gun(0x4b00_0009, 0) && !gun(0x4b00_0009, 0x10));
}
