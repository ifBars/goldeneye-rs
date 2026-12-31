use super::*;

#[test]
fn a_weapon_sound_is_also_looked_for_in_the_banks_of_its_weapons() {
    let row = |bank, shot| WeaponSounds {
        bank,
        split_screen_shot: vec![shot],
        dry_fire: Some(9),
        ..WeaponSounds::default()
    };
    let weapons = BTreeMap::from([
        (1, row(Some(0x2d50_0036), 5)),
        (2, row(Some(0x2d50_004a), 5)),
        (3, row(None, 6)),
    ]);
    let banks = weapon_banks(&weapons);
    let both = BTreeSet::from([0x2d50_0036, 0x2d50_004a]);
    assert_eq!((&banks[&5], &banks[&9]), (&both, &both));
    assert!(banks[&6].is_empty());
}
