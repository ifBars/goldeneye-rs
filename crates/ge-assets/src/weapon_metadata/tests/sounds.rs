use super::*;

const ADDRESS: usize = 0x10;
const PRIMARY: usize = 0x100;
const INVENTORY: usize = 0x200;
const SOUNDS: usize = 0x300;

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn fixture(sound_rows: u32) -> Vec<u8> {
    let mut bytes = vec![0; 0x500];
    for (group, block, rows) in [(0, PRIMARY, 2), (4, INVENTORY, 2), (6, SOUNDS, sound_rows)] {
        let field = ADDRESS + 4 + group * 4;
        put(&mut bytes, field, (block - field) as u32);
        put(&mut bytes, block, rows);
    }
    for row in 0..2 {
        put(
            &mut bytes,
            PRIMARY + 4 + row * 0x44,
            0x4b00_0001 + row as u32,
        );
        put(&mut bytes, INVENTORY + 8 + row * 0x24, 0x0200_0001);
        for word in 1..26 {
            let sound = 0x2d70_0000 + (row * 0x100 + word * 4) as u32;
            put(&mut bytes, SOUNDS + 4 + row * 0x68 + word * 4, sound);
        }
    }
    put(&mut bytes, SOUNDS + 4 + 0x64, 0x2d50_0036);
    put(&mut bytes, SOUNDS + 4 + 0x18, NONE);
    put(&mut bytes, SOUNDS + 4 + 0x2c, NONE);
    bytes
}

#[test]
fn named_columns_are_read_and_absent_sounds_skipped() {
    let bytes = fixture(2);
    let sheet = spreadsheet::read_at(&bytes, ADDRESS).unwrap();
    let weapons = from_sheet(&sheet, 8).unwrap();
    let first = &weapons[&0x4b00_0001];
    assert_eq!(first.split_screen_shot, [0x2d70_0014, 0x2d70_001c]);
    assert_eq!(first.bank, Some(0x2d50_0036));
    assert_eq!(weapons[&0x4b00_0002].bank, None);
    assert_eq!(
        first.all().collect::<Vec<_>>(),
        [0x14, 0x1c, 0x58, 0x5c, 0x60].map(|word| 0x2d70_0000 + word)
    );
    assert_eq!(first.dry_fire, None);
    assert_eq!(first.simple_reload, Some(0x2d70_0058));
    assert_eq!(first.weapon_pickup, Some(0x2d70_005c));
    assert_eq!(first.ammunition_pickup, Some(0x2d70_0060));
    assert_eq!(weapons[&0x4b00_0002].dry_fire, Some(0x2d70_012c));
    // The first row registering a shared inventory key wins.
    assert_eq!(&weapons[&0x0200_0001], first);
}

#[test]
fn unequal_or_excessive_rows_are_errors() {
    for (rows, budget) in [(1, 8), (2, 1)] {
        let bytes = fixture(rows);
        let sheet = spreadsheet::read_at(&bytes, ADDRESS).unwrap();
        assert!(from_sheet(&sheet, budget).is_err());
    }
}
