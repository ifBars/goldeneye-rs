use super::*;

fn word(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

const BLOCK: usize = 0x200;

/// Synthetic objectives resource: one sheet, group zero with three rows.
fn fixture() -> Vec<u8> {
    let mut data = vec![0; 0x300];
    word(&mut data, 0, 0x4745_4f4d);
    word(&mut data, 4, OBJECTIVE_RESOURCE);
    word(&mut data, 8, 263);
    word(&mut data, 0x14, 0x300);
    word(&mut data, 0x18, 0x300);
    word(&mut data, 0x98, 0x0001_0001);
    word(&mut data, 0x9c, 0x100 - 0x9c);
    word(&mut data, 0x100, OBJECTIVE_SHEET);
    word(&mut data, 0x108, 0x180);
    word(&mut data, 0x10c, u32::MAX);
    word(&mut data, 0x180, 0x1234_5678);
    word(&mut data, 0x184, (BLOCK - 0x184) as u32);
    word(&mut data, BLOCK, 3);
    // Unsorted keys and a duplicate are preserved; ordering is a core rule.
    for (index, key) in [0x7000_0002_u32, 0x7000_0001, 0x7000_0002]
        .into_iter()
        .enumerate()
    {
        let at = BLOCK + 4 + index * OBJECTIVE_ROW_BYTES;
        word(&mut data, at, key);
        word(&mut data, at + 4, 0x0100_0000 + index as u32);
        word(&mut data, at + 8, u32::MAX);
        word(&mut data, at + 0xc, 0x7fc0_0001);
        word(&mut data, at + 0x10, 0x5500_0000 + index as u32);
        data[at + 0x14] = index as u8;
        data[at + 0x15] = 0xff - index as u8;
        data[at + 0x16..at + 0x18].copy_from_slice(&(0x8000_u16 + index as u16).to_be_bytes());
    }
    data
}

fn budget() -> Budget {
    Budget { rows: 3 }
}

#[test]
fn rows_preserve_source_order_duplicates_and_every_raw_field() {
    let sheet = ObjectiveSheet::read(&Edb::parse(fixture()).unwrap(), budget()).unwrap();
    assert_eq!(sheet.first_row_address(), BLOCK + 4);
    let keys: Vec<u32> = sheet.rows().iter().map(|row| row.key).collect();
    assert_eq!(keys, [0x7000_0002, 0x7000_0001, 0x7000_0002]);
    let row = sheet.rows()[2];
    assert_eq!(
        row,
        ObjectiveRow {
            key: 0x7000_0002,
            level_resource_raw: 0x0100_0002,
            title_text_raw: u32::MAX,
            detail_text_raw: 0x7fc0_0001,
            hint_raw: 0x5500_0002,
            flag_raw: 2,
            difficulty_raw: 0xfd,
            state_raw: 0x8002,
        }
    );
    assert_eq!(sheet.into_rows().len(), 3);
}

#[test]
fn present_empty_group_is_empty_but_absent_sheet_or_group_is_an_error() {
    let mut bytes = fixture();
    word(&mut bytes, BLOCK, 0);
    let sheet = ObjectiveSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 0 }).unwrap();
    assert!(sheet.rows().is_empty());

    let mut bytes = fixture();
    word(&mut bytes, 0x100, 0x1400_ffff);
    assert!(ObjectiveSheet::read(&Edb::parse(bytes).unwrap(), budget()).is_err());

    let mut bytes = fixture();
    word(&mut bytes, 0x184, 0);
    assert!(ObjectiveSheet::read(&Edb::parse(bytes).unwrap(), budget()).is_err());
}

#[test]
fn identity_budget_and_truncation_are_checked_before_returning_rows() {
    let mut bytes = fixture();
    word(&mut bytes, 4, 0x0109_ffff);
    assert!(ObjectiveSheet::read(&Edb::parse(bytes).unwrap(), budget()).is_err());

    let edb = Edb::parse(fixture()).unwrap();
    assert!(ObjectiveSheet::read(&edb, Budget { rows: 2 }).is_err());

    let mut bytes = fixture();
    word(&mut bytes, BLOCK, 40);
    assert!(ObjectiveSheet::read(&Edb::parse(bytes).unwrap(), Budget { rows: 40 }).is_err());
}
