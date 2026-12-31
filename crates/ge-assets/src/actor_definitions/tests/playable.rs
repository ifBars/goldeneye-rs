use super::super::{Budget, RESOURCE, SHEET};
use super::*;
use crate::edb::Edb;

const EMPTY: u32 = u32::MAX;
const ROW_BYTES: usize = 0x44;

/// Authored rows: key, group, main skin, second skin, second texture. Every key
/// below 9 has arms.
fn sheet(rows: &[[u32; 5]]) -> Edb {
    let mut b = vec![0u8; 0x600];
    let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_be_bytes());
    for (at, v) in [
        (0, 0x4745_4f4d),
        (4, RESOURCE),
        (8, 263),
        (0x14, 0x600),
        (0x18, 0x600),
        (0x98, 0x0001_0001),
        (0x9c, 0x100 - 0x9c),
        (0x100, SHEET),
        (0x108, 0x180),
        (0x184, 0x200 - 0x184),
        (0x200, rows.len() as u32),
        (0x188, 0x500 - 0x188),
        (0x500, 8),
    ] {
        put(at, v);
    }
    for (index, &[key, group, main, second, texture]) in rows.iter().enumerate() {
        let row = 0x204 + index * ROW_BYTES;
        let words = [
            key,
            group,
            0x4300_0001,
            0x0102_0017,
            0,
            0,
            0x010a_0001,
            main,
            second,
            EMPTY,
            EMPTY,
            texture,
            EMPTY,
        ];
        for (place, word) in words.into_iter().enumerate() {
            put(row + place * 4, word);
        }
    }
    for key in 1..9 {
        let row = 0x504 + (key as usize - 1) * 0x18;
        put(row, key);
        put(row + 4, 0x010a_0100 + key);
    }
    Edb::parse(b).unwrap()
}

fn read(edb: &Edb) -> Result<Vec<PlayableCharacter>> {
    playable(&Definitions::read(edb, Budget::default()).unwrap())
}

#[test]
fn characters_come_group_by_group_with_their_skins() {
    let edb = sheet(&[
        [1, GROUPS[3], 0x0d00_0001, EMPTY, EMPTY],
        [2, 0x4d00_0008, 0x0d00_0002, EMPTY, EMPTY],
        [3, GROUPS[0], 0x0d00_0003, 0x0d00_0004, 0x0600_0001],
        [4, GROUPS[3], 0x0d00_0005, EMPTY, EMPTY],
        [3, GROUPS[0], 0x0d00_0006, EMPTY, EMPTY],
    ]);
    let found = read(&edb).unwrap();
    let keys: Vec<_> = found.iter().map(|character| character.key).collect();
    assert_eq!(keys, [3, 1, 4]);
    let part = |skin, texture| CharacterSkin { skin, texture };
    let parts = [
        part(0x0d00_0003, None),
        part(0x0d00_0004, Some(0x0600_0001)),
    ];
    assert_eq!(found[0].skins, parts);
    assert_eq!(found[0].arms_file, 0x010a_0103);
    assert_eq!((found[0].file, found[0].name), (0x010a_0001, 0x4300_0001));
}

#[test]
fn a_character_without_a_usable_skin_or_arms_is_an_error() {
    for main in [EMPTY, 0x0600_0001] {
        assert!(read(&sheet(&[[1, GROUPS[0], main, EMPTY, EMPTY]])).is_err());
    }
    let no_arms = sheet(&[[9, GROUPS[0], 0x0d00_0001, EMPTY, EMPTY]]);
    assert!(read(&no_arms).is_err());
}
