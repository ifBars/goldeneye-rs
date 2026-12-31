use super::*;

const KEY: u32 = 0x4b00_0010;
const ITEM: u32 = 0x0200_0ff0;
const FLASHES: usize = 0x700;

fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

/// A gun, and the row silenced guns share.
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
        (0x194, 0x600 - 0x194),
        (0x198, FLASHES as u32 - 0x198),
        (0x200, 2),
        (0x600, 2),
        (FLASHES, 2),
    ] {
        put(&mut b, at, v);
    }
    for (i, key) in [KEY, SILENCED_ROW].into_iter().enumerate() {
        put(&mut b, 0x204 + i * 0x44, key);
        put(&mut b, 0x604 + i * 0x24, key);
        put(&mut b, 0x604 + i * 0x24 + 4, ITEM + i as u32);
        let row = FLASHES + 4 + i * FLASH_BYTES;
        put(&mut b, row, key);
        for word in 1..21 {
            put(&mut b, row + word * 4, (i as u32 + 1) * 0x100 + word as u32);
        }
    }
    // The first gun has only one effect while aiming alone.
    put(&mut b, FLASHES + 4 + 5 * 4, u32::MAX);
    put(&mut b, FLASHES + 4 + 6 * 4, u32::MAX);
    b
}

#[test]
fn a_gun_has_effects_for_each_way_of_playing() {
    let edb = Edb::parse(fixture()).unwrap();
    let three = |first: u32| [Some(first), Some(first + 1), Some(first + 2)];
    assert_eq!(
        find_muzzle_flash(&edb, ITEM, 4).unwrap(),
        Some(MuzzleFlash {
            alone: [three(0x101), [Some(0x104), None, None]],
            split: [three(0x107), three(0x10a)],
        })
    );
    let silenced = find_silenced_flash(&edb, 4).unwrap().unwrap();
    assert_eq!(silenced.split[0], three(0x207));
    assert_eq!(find_muzzle_flash(&edb, 0x0200_0001, 4).unwrap(), None);
}

#[test]
fn a_row_of_another_gun_is_an_error() {
    let mut data = fixture();
    put(&mut data, FLASHES + 4, KEY + 1);
    let edb = Edb::parse(data).unwrap();
    assert!(find_muzzle_flash(&edb, ITEM, 4).is_err());
}
