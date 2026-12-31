use super::*;

const EMPTY: u32 = u32::MAX;

/// Authored rows: key, main, sidearm, main attachment, sidearm attachment.
fn sheet(rows: &[[u32; 5]]) -> Edb {
    sheet_with_perks(rows, &[])
}

/// `perks` go into the words after the sidearm of every row.
fn sheet_with_perks(rows: &[[u32; 5]], perks: &[u32]) -> Edb {
    let mut b = vec![0u8; 0x400];
    let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_be_bytes());
    for (at, v) in [
        (0, 0x4745_4f4d),
        (4, LOADOUT_RESOURCE),
        (8, 263),
        (0x14, 0x400),
        (0x18, 0x400),
        (0x98, 0x0001_0001),
        (0x9c, 0x100 - 0x9c),
        (0x100, LOADOUT_SHEET),
        (0x108, 0x180),
        (0x184, 0x200 - 0x184),
        (0x200, rows.len() as u32),
    ] {
        put(at, v);
    }
    for (i, [key, main, sidearm, first, second]) in rows.iter().enumerate() {
        let row = 0x204 + i * ROW_BYTES;
        for (at, v) in [
            (0, key),
            (0x04, &(0x4300_0000 + key)),
            (0x08, main),
            (0x0c, sidearm),
            (0x1c, first),
            (0x20, second),
        ] {
            put(row + at, *v);
        }
        for (at, v) in perks.iter().enumerate() {
            put(row + 0x10 + 4 * at, *v);
        }
    }
    Edb::parse(b).unwrap()
}

#[test]
fn a_loadout_names_both_guns_and_their_attachments() {
    let edb = sheet(&[
        [1, 0x4b00_0001, EMPTY, EMPTY, EMPTY],
        [2, 0x4b00_0002, 0x4b00_0003, 0x7d07_0004, 0x7d07_0001],
    ]);
    let found = |key| find_loadout(&edb, key, 4).unwrap();
    let gun = |row_key, attachment_flags| LoadoutGun {
        row_key,
        attachment_flags,
    };
    assert_eq!(
        found(2),
        Some(Loadout {
            label: 0x4300_0002,
            main: gun(0x4b00_0002, 0x10),
            sidearm: Some(gun(0x4b00_0003, 0)),
            perks: [None; 3],
        })
    );
    assert_eq!(found(1).unwrap().sidearm, None);
    assert_eq!(found(3), None);
}

#[test]
fn rows_that_do_not_fit_the_layout_are_errors() {
    for row in [
        [1, EMPTY, 0x4b00_0003, EMPTY, EMPTY],
        [1, 0x0200_0001, EMPTY, EMPTY, EMPTY],
        [1, 0x4b00_0001, EMPTY, 0x7d07_0099, EMPTY],
    ] {
        assert!(find_loadout(&sheet(&[row]), 1, 4).is_err(), "{row:x?}");
    }
    let edb = sheet(&[[1, 0x4b00_0001, EMPTY, EMPTY, EMPTY]; 3]);
    assert!(find_loadout(&edb, 1, 2).is_err(), "over the row limit");
}

#[test]
fn perks_are_the_words_with_a_perk_key() {
    let row = [[1, 0x4b00_0001, EMPTY, EMPTY, EMPTY]];
    let perks = |words: &[u32]| find_loadout(&sheet_with_perks(&row, words), 1, 4);
    assert_eq!(
        perks(&[0x7d06_0002, 5, 0x7d06_000e])
            .unwrap()
            .unwrap()
            .perks,
        [Some(0x7d06_0002), Some(0x7d06_000e), None]
    );
}
