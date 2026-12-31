use super::*;

const KEY: u32 = 0x4b00_0010;
const ITEM: u32 = 0x0200_0ff0;

fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

/// Two authored rows; the second is the weapon under test.
fn fixture() -> Vec<u8> {
    let mut b = vec![0; 0x900];
    for (at, v) in [
        (0, 0x4745_4f4d),
        (4, RESOURCE),
        (8, 263),
        (0x14, 0x900),
        (0x18, 0x900),
        (0x98, 0x0001_0001),
        (0x9c, 0x100 - 0x9c),
        (0x100, SHEET),
        (0x108, 0x180),
        (0x184, 0x200 - 0x184),
        (0x188, 0x400 - 0x188),
        (0x18c, 0x600 - 0x18c),
        (0x194, 0x800 - 0x194),
        (0x200, 2),
        (0x400, 2),
        (0x600, 2),
        (0x800, 2),
    ] {
        put(&mut b, at, v);
    }
    for (i, key) in [0x4b00_0001, KEY].into_iter().enumerate() {
        put(&mut b, 0x204 + i * 0x44, key);
        put(&mut b, 0x404 + i * 0x84, key);
        put(&mut b, 0x604 + i * 0x84, key);
        put(&mut b, 0x804 + i * 0x24, key);
        put(&mut b, 0x804 + i * 0x24 + 4, ITEM + i as u32);
    }
    let row = 0x204 + 0x44;
    b[row + 0x0d] = 12;
    b[row + 0x0e] = 5;
    b[row + 0x0f] = 1;
    for (at, v) in [(0x10, 4f32), (0x14, 200.), (0x3c, 12.), (0x40, 1.)] {
        put(&mut b, row + at, v.to_bits());
    }
    for at in 0..4 {
        put(&mut b, row + 0x28 + at * 4, 0x4b10_0001 + at as u32);
        put(
            &mut b,
            0x404 + 0x84 + 4 + at * 4,
            (at as f32 + 1.).to_bits(),
        );
        put(
            &mut b,
            0x604 + 0x84 + 4 + at * 4,
            (at as f32 + 10.).to_bits(),
        );
    }
    // The ten accuracy numbers and the crouch factor follow the damage.
    for i in 0..11 {
        put(
            &mut b,
            0x604 + 0x84 + 0x14 + i * 4,
            (i as f32 + 40.).to_bits(),
        );
    }
    put(&mut b, 0x604 + 0x84 + 0x50, 33f32.to_bits());
    put(&mut b, 0x804 + 0x24 + 0x18, 0x0200_0aa1);
    put(&mut b, 0x804 + 0x24 + 0x1c, 0x0200_0aa2);
    b
}

#[test]
fn every_field_comes_from_its_own_group_and_row() {
    let edb = Edb::parse(fixture()).unwrap();
    let row = find_combat(&edb, ITEM + 1, 4).unwrap().unwrap();
    assert_eq!((row.magazine, row.reserve_magazines), (12, 5));
    assert_eq!(
        (
            row.rounds_per_second,
            row.projectile_speed,
            row.projectile_life
        ),
        (4., 200., 1.)
    );
    assert_eq!(
        row.modes_raw,
        [0x4b10_0001, 0x4b10_0002, 0x4b10_0003, 0x4b10_0004]
    );
    let set = |first: f32| Damage {
        near: first,
        near_distance: first + 1.,
        far_distance: first + 2.,
        far: first + 3.,
    };
    assert_eq!((row.single_player, row.multiplayer), (set(1.), set(10.)));
    assert_eq!(row.multiplayer_aimed_view, 33.);
    let accuracy = |first: f32| AccuracyRow {
        still: first,
        moving: first + 1.,
        kick: first + 2.,
        recovery_seconds: first + 3.,
        settle_seconds: first + 4.,
    };
    assert_eq!(
        (row.multiplayer_hip, row.multiplayer_aimed),
        (accuracy(40.), accuracy(45.))
    );
    assert_eq!(row.multiplayer_crouched_accuracy, 50.);
    assert_eq!(
        (row.reserve_key, row.magazine_key),
        (0x0200_0aa1, 0x0200_0aa2)
    );
    assert!(find_combat(&edb, 0x0200_0001, 4).unwrap().is_none());
    assert_eq!(find_combat_row(&edb, KEY, 4).unwrap(), Some(row));
    assert!(find_combat_row(&edb, ITEM + 1, 4).unwrap().is_none());
}

#[test]
fn modes_run_from_the_starting_one_to_the_first_gap() {
    let edb = Edb::parse(fixture()).unwrap();
    let row = find_combat(&edb, ITEM + 1, 4).unwrap().unwrap();
    let mode = |raw| {
        let mut row = row;
        row.modes_raw = [raw, 0x4b10_0001, u32::MAX, 0x4b10_0002];
        row.modes()
    };
    for (raw, expected) in [
        (0x4b10_0001, vec![Mode::Semi, Mode::Semi]),
        (0x4b10_0002, vec![Mode::Automatic, Mode::Semi]),
        (0x4b10_0003, vec![Mode::Burst(3), Mode::Semi]),
        (0x4b10_0004, vec![Mode::Burst(5), Mode::Semi]),
        (0x4b10_0005, vec![Mode::Launcher, Mode::Semi]),
        (u32::MAX, vec![]),
        (0, vec![]),
    ] {
        assert_eq!(mode(raw).unwrap(), expected);
    }
    assert!(mode(7).is_err());
}

#[test]
fn a_layout_that_does_not_line_up_is_an_error() {
    for (at, value) in [
        (0x604 + 0x84, 0x4b00_0099),
        (0x600, 1),
        (0x18c, 0),
        (0x204 + 0x44 + 0x10, f32::NAN.to_bits()),
    ] {
        let mut bytes = fixture();
        put(&mut bytes, at, value);
        let edb = Edb::parse(bytes).unwrap();
        assert!(find_combat(&edb, ITEM + 1, 4).is_err(), "{at:#x}");
    }
}

#[test]
fn a_marked_row_of_the_same_gun_is_its_variant() {
    let mut b = fixture();
    // The row under test becomes another row of the first one's gun.
    put(&mut b, 0x804 + 0x24 + 4, ITEM);
    let find = |b: &[u8], variant| {
        let edb = Edb::parse(b.to_vec()).unwrap();
        let row = find_combat_variant(&edb, ITEM, variant, 4).unwrap();
        row.map(|row| row.magazine)
    };
    assert_eq!(find(&b, Variant::Silenced), None);
    b[0x204 + 0x44 + 8] = 1;
    assert_eq!(find(&b, Variant::Silenced), Some(12));
    assert_eq!(find(&b, Variant::Launcher), None);
    b[0x204 + 0x44 + 9] = 1;
    assert_eq!(find(&b, Variant::Launcher), Some(12));
}
