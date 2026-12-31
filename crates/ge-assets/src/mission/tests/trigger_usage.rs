use super::*;
use crate::mission::trigger_scripts::{Budget, PROGRAM_VERSION};

const BLOCK: usize = 0x100;
const ROWS: usize = 0x140;
const DIRECTORY: usize = 0x300;
const PROGRAM: usize = 0x340;

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn relative(data: &mut [u8], field: usize, target: usize) {
    word(data, field, (target as i32 - field as i32) as u32);
}

fn table() -> Table {
    Table {
        name: "maps",
        count: 1,
        hash_size_raw: 1,
        offset: 0x20,
    }
}

const BUDGET: Budget = Budget {
    maps: 1,
    rows: 8,
    types: 8,
    scripts: 8,
};

/// One synthetic map. Each row is its property mask and the property words.
fn map(rows: &[(u32, &[u32])]) -> Vec<u8> {
    let mut bytes = vec![0; 0x400];
    word(&mut bytes, 0x20, 0x0500_00a5);
    word(&mut bytes, 0x28, 0x80);
    word(&mut bytes, 0x80, 0x500);
    relative(&mut bytes, 0x80 + 0x58, BLOCK);
    word(&mut bytes, BLOCK, rows.len() as u32);
    relative(&mut bytes, BLOCK + 4, 0x118);
    relative(&mut bytes, BLOCK + 8, DIRECTORY);
    relative(&mut bytes, BLOCK + 12, 0x2f0);
    word(&mut bytes, 0x2f0, 85);
    for (index, (mask, properties)) in rows.iter().enumerate() {
        let record = ROWS + index * 0x60;
        relative(&mut bytes, 0x118 + index * 8, record);
        word(&mut bytes, record + 8, *mask);
        for (slot, value) in properties.iter().enumerate() {
            word(&mut bytes, record + 0x30 + slot * 4, *value);
        }
    }
    relative(&mut bytes, DIRECTORY, PROGRAM);
    // Entry 1 is empty and entry 2 runs past the end of the file.
    relative(&mut bytes, DIRECTORY + 16, 0x3f0);
    bytes[PROGRAM + 0x25] = 1;
    bytes[PROGRAM + 0x30] = PROGRAM_VERSION;
    bytes[PROGRAM + 0x34] = 0x17;
    bytes
}

#[test]
fn rows_report_their_kind_and_the_script_after_the_lower_properties() {
    let bytes = map(&[
        (0x0000_0003, &[7, 7]),
        (0x0400_0005, &[7, 7, 0]),
        (0x0400_0000, &[u32::MAX]),
    ]);
    let rows = read(&bytes, &table(), 0x8500_0000, BUDGET)
        .unwrap()
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.native_type_index == 85));
    assert_eq!(rows[0].script, Script::Absent);
    let Script::Program(program) = &rows[1].script else {
        panic!("script expected");
    };
    assert_eq!(program.instructions[0].op, 0x17);
    assert_eq!(rows[2].script, Script::Absent);
}

#[test]
fn empty_broken_and_foreign_version_scripts_are_told_apart() {
    let mut bytes = map(&[
        (0x0400_0000, &[1]),
        (0x0400_0000, &[2]),
        (0x0400_0000, &[0]),
    ]);
    bytes[PROGRAM + 0x30] = PROGRAM_VERSION + 1;
    let rows = read(&bytes, &table(), 0x8500_0000, BUDGET)
        .unwrap()
        .unwrap();
    let scripts: Vec<_> = rows.into_iter().map(|row| row.script).collect();
    assert_eq!(
        scripts,
        [Script::Absent, Script::Unreadable, Script::Unreadable]
    );
}

#[test]
fn a_map_without_scripts_needs_no_directory() {
    let mut bytes = map(&[(0, &[])]);
    word(&mut bytes, BLOCK + 8, 0);
    let rows = read(&bytes, &table(), 0x8500_0000, BUDGET)
        .unwrap()
        .unwrap();
    assert_eq!(rows[0].script, Script::Absent);
    assert_eq!(read(&bytes, &table(), 0x0500_0001, BUDGET).unwrap(), None);
}
