use super::*;
use crate::edb::Edb;
use anyhow::Result;

const LEN: usize = 0x400;
const BODY: usize = 0x200;
const PARTS: usize = 0x290;
const ENTITY: usize = 0x2d0;
const LIST: usize = 0x2e0;
const FIRST: usize = 0x2f0;
const SECOND: usize = 0x300;
const DATA: usize = 0x320;

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn relative(data: &mut [u8], field: usize, target: usize) {
    word(data, field, (target as i64 - field as i64) as i32 as u32);
}

/// One boneless skin with two parts: the first has two binding headers over
/// four opaque blocks, the second has none.
fn fixture() -> Vec<u8> {
    let mut data = vec![0; LEN];
    for (at, value) in [
        (0, 0x4745_4f4d),
        (4, 0x010a_00c1),
        (8, 263),
        (0x14, LEN as u32),
        (0x18, LEN as u32),
        (0x50, 0x0001_0001),
        (0x60, 0x0001_0001),
        (0x100, 0x0d00_00c1),
        (0x108, BODY as u32),
        (0x130, 0x8200_0000),
        (0x138, ENTITY as u32),
        (ENTITY, 0x601),
        (BODY, 0x200),
        (BODY + 0x68, 1),
        (BODY + 0x78, 1),
        (PARTS + 4, 2),
        (PARTS + 8, 7),
        (PARTS + 0xc, 0x8200_0000),
        (PARTS + 0x10, u32::MAX),
        (PARTS + 0x20, 0x8200_0000),
        (FIRST, 3),
        (SECOND, 2),
    ] {
        word(&mut data, at, value);
    }
    relative(&mut data, 0x54, 0x130);
    relative(&mut data, 0x64, 0x100);
    relative(&mut data, BODY + 0x6c, PARTS);
    relative(&mut data, PARTS, LIST);
    relative(&mut data, LIST, FIRST);
    relative(&mut data, LIST + 4, SECOND);
    for (header, blocks) in [(FIRST, [0, 6]), (SECOND, [12, 16])] {
        relative(&mut data, header + 4, DATA + blocks[0]);
        relative(&mut data, header + 8, DATA + blocks[1]);
    }
    for (index, byte) in (1..=16).enumerate() {
        data[DATA + index] = byte;
    }
    data
}

fn parts(data: Vec<u8>, budget: PartBudget) -> Result<Vec<Part>> {
    let edb = Edb::parse(data)?;
    let skin = edb
        .skin(0x0d00_00c1, super::super::Budget { skins: 4, bones: 8 })?
        .expect("fixture skin");
    edb.skin_parts(&skin, budget)
}

#[test]
fn parts_keep_their_group_reference_and_binding_outline() {
    let parts = parts(fixture(), PartBudget::default()).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!((parts[0].group, parts[1].group), (Group::At68, Group::At78));
    assert_eq!((parts[0].word_8_raw, parts[0].word_10_raw), (7, u32::MAX));
    assert_eq!((parts[0].entity_index, parts[0].entity_type), (0, 0x601));
    assert!(parts[1].bindings.is_empty());

    let [first, second] = parts[0].bindings.as_slice() else {
        panic!("two headers")
    };
    assert_eq!((first.count, second.count), (3, 2));
    assert_eq!(first.blocks.each_ref().map(|b| b.span), [Some(6); 2]);
    assert_eq!(
        (first.blocks[1].byte_min, first.blocks[1].byte_max),
        (Some(7), Some(12))
    );
    // Nothing the skin names follows the last block.
    assert_eq!(second.blocks[0].span, Some(4));
    assert_eq!(second.blocks[1].span, None);
}

#[test]
fn malformed_or_oversized_parts_are_errors() {
    for (at, value) in [
        (PARTS + 0xc, 0x8200_0001), // entity outside the directory
        (PARTS, 0),                 // counted list without a pointer
        (LIST, 0),                  // absent header
        (BODY + 0x6c, 0),           // counted parts without a list
        (BODY + 0x68, u32::MAX),    // part count beyond the budget
        (PARTS + 4, u32::MAX),      // binding count beyond the budget
    ] {
        let mut data = fixture();
        word(&mut data, at, value);
        assert!(parts(data, PartBudget::default()).is_err(), "{at:#x}");
    }
    let budget = PartBudget {
        bindings: 1,
        ..PartBudget::default()
    };
    assert!(parts(fixture(), budget).is_err());
}

#[test]
fn a_skin_without_parts_reads_no_list() {
    let mut data = fixture();
    word(&mut data, BODY + 0x68, 0);
    word(&mut data, BODY + 0x78, 0);
    word(&mut data, BODY + 0x6c, 0);
    assert!(parts(data, PartBudget::default()).unwrap().is_empty());
}
