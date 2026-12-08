use super::*;

fn word(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

const BLOCK: usize = 0x200;

/// Synthetic hint resource: one sheet, group zero with three authored rows.
fn fixture() -> Vec<u8> {
    let mut data = vec![0; 0x400];
    word(&mut data, 0, 0x4745_4f4d);
    word(&mut data, 4, HINT_RESOURCE);
    word(&mut data, 8, 263);
    word(&mut data, 0x14, 0x400);
    word(&mut data, 0x18, 0x400);
    word(&mut data, 0x98, 0x0001_0001);
    word(&mut data, 0x9c, 0x100 - 0x9c);
    word(&mut data, 0x100, HINT_SHEET);
    word(&mut data, 0x108, 0x180);
    word(&mut data, 0x10c, u32::MAX);
    word(&mut data, 0x180, 0x0000_0001);
    word(&mut data, 0x184, (BLOCK - 0x184) as u32);
    word(&mut data, BLOCK, 3);
    for (index, key) in [0x6600_0002_u32, 0x6600_0001, 0x6600_0002]
        .into_iter()
        .enumerate()
    {
        let at = BLOCK + 4 + index * HINT_ROW_BYTES;
        word(&mut data, at, key);
        word(&mut data, at + 4, 0x5500_0100 + index as u32);
        for body in 0..HINT_BODY_TOKENS {
            word(
                &mut data,
                at + 8 + 4 * body,
                0x5500_1000 + (index * 32 + body) as u32,
            );
        }
        word(&mut data, at + 0x58, 0x10 + index as u32);
        word(&mut data, at + 0x5c, 0x7700_0003);
        word(&mut data, at + 0x60, u32::MAX - index as u32);
        word(&mut data, at + 0x64, index as u32);
    }
    data
}

#[test]
fn rows_preserve_source_order_duplicates_and_every_raw_word() {
    let sheet = HintSheet::read(&Edb::parse(fixture()).unwrap(), Budget { rows: 3 }).unwrap();
    assert_eq!(sheet.first_row_address(), BLOCK + 4);
    let keys: Vec<u32> = sheet.rows().iter().map(|row| row.key).collect();
    assert_eq!(keys, [0x6600_0002, 0x6600_0001, 0x6600_0002]);
    let row = sheet.rows()[2];
    assert_eq!(row.title_text_raw, 0x5500_0102);
    assert_eq!(row.body_text_raw[0], 0x5500_1040);
    assert_eq!(row.body_text_raw[19], 0x5500_1053);
    assert_eq!(row.picture_raw, 0x12);
    assert_eq!(row.icon_raw, 0x7700_0003);
    assert_eq!(row.next_hint_raw, u32::MAX - 2);
    assert_eq!(row.flags_raw, 2);
    assert_eq!(sheet.into_rows().len(), 3);
}

#[test]
fn absent_sheet_or_group_is_an_error_and_empty_group_is_empty() {
    let mut bytes = fixture();
    word(&mut bytes, BLOCK, 0);
    let sheet = HintSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 0 }).unwrap();
    assert!(sheet.rows().is_empty());

    let mut bytes = fixture();
    word(&mut bytes, 0x100, 0x1400_ffff);
    assert!(HintSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 3 }).is_err());

    let mut bytes = fixture();
    word(&mut bytes, 0x184, 0);
    assert!(HintSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 3 }).is_err());
}

#[test]
fn identity_budget_and_truncation_are_checked() {
    let mut bytes = fixture();
    word(&mut bytes, 4, 0x0109_ffff);
    assert!(HintSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 3 }).is_err());

    let edb = Edb::parse(fixture()).unwrap();
    assert!(HintSheet::read(&edb, Budget { rows: 2 }).is_err());

    let mut bytes = fixture();
    word(&mut bytes, BLOCK, 40);
    assert!(HintSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 40 }).is_err());
}
