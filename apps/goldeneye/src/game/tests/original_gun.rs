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
        reserve_key: 0,
        magazine_key: 0,
    }
}

#[test]
fn a_row_becomes_a_weapon_with_its_multiplayer_numbers() {
    let spec = spec(&row()).unwrap();
    assert_eq!((spec.magazine, spec.reserve), (8, 24));
    assert_eq!((spec.shot_interval, spec.range), (0.25, 100.));
    assert_eq!(spec.mode, FireMode::Burst(3));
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
        assert!(spec(&bad).is_err());
    }
}
