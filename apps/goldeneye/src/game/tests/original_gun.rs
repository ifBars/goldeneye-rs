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
        loads_single_rounds: false,
        rounds_per_second: 4.,
        projectile_speed: 50.,
        projectile_life: 2.,
        pellet_spread_raw: u32::MAX,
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
    assert!((spec.mission_damage.at(0.) - 0.7).abs() < 1e-6);
    assert!((spec.damage.at(30.) - 0.1).abs() < 1e-6);
    assert!(ge_core::combat::Weapon::new(spec).is_ok());
}

#[test]
fn only_shotguns_fire_pellets() {
    let shotgun = CombatRow {
        inventory_key: SHOTGUNS[1],
        pellet_spread_raw: 20f32.to_bits(),
        ..row()
    };
    let pellets = spec(&shotgun, HANDLING).unwrap().pellets;
    assert_eq!(pellets.count, 5);
    assert!((pellets.cone.to_degrees() - 4.5).abs() < 1e-3);
    assert_eq!(spec(&row(), HANDLING).unwrap().pellets, Pellets::ONE);
    for pellet_spread_raw in [0, 20, u32::MAX, 1e6f32.to_bits()] {
        let bad = CombatRow {
            pellet_spread_raw,
            ..shotgun
        };
        assert!(spec(&bad, HANDLING).is_err());
    }
}

#[test]
fn only_rockets_fly() {
    let rocket = CombatRow {
        inventory_key: ROCKETS,
        ..row()
    };
    let flight = spec(&rocket, HANDLING).unwrap().flight.unwrap();
    assert_eq!((flight.speed, flight.drop, flight.life), (50., 0., 2.));
    assert_eq!(spec(&row(), HANDLING).unwrap().flight, None);
}

#[test]
fn sights_narrow_the_view_and_steady_the_gun() {
    let plain = spec(&row(), HANDLING).unwrap();
    let reflex = Sight::of(REFLEX).unwrap().applied(plain);
    let acog = Sight::of(ACOG).unwrap().applied(plain);
    assert!((reflex.aimed_view - 25.2).abs() < 1e-4);
    assert!((acog.aimed_view - 21.84).abs() < 1e-4);
    for sight in [reflex, acog] {
        assert!((sight.hip.still - 0.824).abs() < 1e-5);
        assert_eq!(sight.aimed.still, 1.);
        assert!(sight.hip.kick < plain.hip.kick);
        assert_eq!(sight.damage, plain.damage);
    }
    assert_eq!(Sight::of(SILENCER | LAUNCHER), None);
}

#[test]
fn a_silencer_takes_the_guns_other_row() {
    let silenced = |row_key| Loadout {
        label: 0,
        main: LoadoutGun {
            row_key,
            attachment_flags: SILENCER,
        },
        sidearm: None,
        perks: [None; 3],
    };
    // Only gun 7 has a silenced row.
    let find = |wanted| {
        let silenced = wanted == Row::Variant(7, Variant::Silenced);
        Ok(match wanted {
            Row::Key(key) => Some(CombatRow {
                inventory_key: key,
                ..row()
            }),
            Row::Variant(..) => silenced.then(|| CombatRow {
                magazine: 9,
                ..row()
            }),
        })
    };
    let magazine = |key| {
        let guns = arsenal(silenced(key), find, |_, _| HANDLING).unwrap();
        guns.held().unwrap().spec().magazine
    };
    assert_eq!(magazine(7), 9);
    assert_eq!(magazine(5), 8, "no silenced row");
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
        perks: [None; 3],
    };
    let find = |wanted| {
        let Row::Key(key) = wanted else {
            return Ok(None);
        };
        Ok((key != 0).then(|| CombatRow {
            inventory_key: key + 1,
            ..row()
        }))
    };
    let handling = |id: GunId, _| Handling {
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
        perks: [None; 3],
    };
    assert!(arsenal(missing, find, handling).is_err());
}

#[test]
fn only_the_two_armed_loadout_codes_give_a_gun() {
    let guns = [0x07, 0x14, 0x13, 0x15].map(|code| level_gun(0x4540_0000 | code));
    assert_eq!(guns, [Some(SILENCED_P99), Some(P99), None, None]);
}

#[test]
fn a_launcher_is_the_rifles_last_mode_with_its_own_row() {
    let loadout = |attachment_flags| Loadout {
        label: 0,
        main: LoadoutGun {
            row_key: 5,
            attachment_flags,
        },
        sidearm: None,
        perks: [None; 3],
    };
    let find = |wanted| {
        Ok(Some(if wanted == Row::Variant(1, Variant::Launcher) {
            CombatRow {
                magazine: 1,
                reserve_magazines: 2,
                modes_raw: [0x4b10_0005, u32::MAX, u32::MAX, u32::MAX],
                ..row()
            }
        } else {
            CombatRow {
                modes_raw: [0x4b10_0002, 0x4b10_0001, 0x4b10_0005, u32::MAX],
                ..row()
            }
        }))
    };
    let mut guns = arsenal(loadout(LAUNCHER), find, |_, _| HANDLING).unwrap();
    assert!(guns.next_mode() && guns.next_mode());
    let gun = guns.held().unwrap();
    assert!(gun.launching());
    assert_eq!((gun.ammo().magazine, gun.ammo().reserve), (1, 2));
    assert_eq!(gun.spec().flight.unwrap().drop, LAUNCHER_DROP);
    let mut plain = arsenal(loadout(0), find, |_, _| HANDLING).unwrap();
    assert!(plain.next_mode() && plain.next_mode());
    assert!(!plain.held().unwrap().launching());
}

#[test]
fn a_loadouts_perks_reach_the_player() {
    let loadout = Loadout {
        label: 0,
        main: LoadoutGun {
            row_key: 1,
            attachment_flags: 0,
        },
        sidearm: None,
        // The last one is a mine.
        perks: [Some(0x7d06_0002), Some(0x7d06_0009), Some(0x7d06_0005)],
    };
    let guns = arsenal(loadout, |_| Ok(Some(row())), |_, _| HANDLING).unwrap();
    assert_eq!(
        guns.perks(),
        Perks {
            hi_cap_magazine: true,
            light_foot: true,
            ..Perks::default()
        }
    );
    assert_eq!(guns.held().unwrap().ammo().magazine, 10, "8 x 1.25");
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
