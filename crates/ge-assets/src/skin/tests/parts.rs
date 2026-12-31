use super::*;
use crate::edb::Edb;
use anyhow::Result;

const LEN: usize = 0x700;
const BODY: usize = 0x200;
const PARTS: usize = 0x290;
const LIST: usize = 0x2c0;
const FIRST: usize = 0x2d0;
const SECOND: usize = 0x300;
const JOINTS: usize = 0x340;
const BONES: usize = 0x380;
const SPLIT_AT: usize = 0x400;
const MESHES: [usize; 2] = [0x480, 0x540];

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn relative(data: &mut [u8], field: usize, target: usize) {
    word(data, field, (target as i64 - field as i64) as i32 as u32);
}
fn bytes(data: &mut [u8], at: usize, values: &[u8]) {
    data[at..at + values.len()].copy_from_slice(values);
}

/// Three bones and two parts. The first part splits into two meshes of three
/// and two positions; the second names one of those meshes without a binding.
fn fixture() -> Vec<u8> {
    let mut data = vec![0; LEN];
    for (at, value) in [
        (0, 0x4745_4f4d),
        (4, 0x010a_00c1),
        (8, 263),
        (0x14, LEN as u32),
        (0x18, LEN as u32),
        (0x50, 0x0002_0002),
        (0x60, 0x0001_0001),
        (0x100, 0x0d00_00c1),
        (0x108, BODY as u32),
        (0x130, 0x8200_0000),
        (0x138, SPLIT_AT as u32),
        (0x144, 0x8200_0001),
        (0x14c, MESHES[0] as u32),
        (BODY, 0x200),
        (BODY + 4, 3),
        (BODY + 0x68, 1),
        (BODY + 0x78, 1),
        (PARTS + 4, 2),
        (PARTS + 8, 7),
        (PARTS + 0xc, 0x8200_0000),
        (PARTS + 0x10, u32::MAX),
        (PARTS + 0x20, 0x8200_0001),
        (SPLIT_AT, SPLIT),
        (SPLIT_AT + 0x54, 2),
        (MESHES[0], MESH),
        (MESHES[0] + 0xa8, 3),
        (MESHES[1], MESH),
        (MESHES[1] + 0xa8, 2),
        (FIRST, 16),
        (SECOND, 12),
    ] {
        word(&mut data, at, value);
    }
    relative(&mut data, 0x54, 0x130);
    relative(&mut data, 0x64, 0x100);
    relative(&mut data, BODY + 0x44, JOINTS);
    relative(&mut data, BODY + 0x48, BONES);
    relative(&mut data, BODY + 0x6c, PARTS);
    relative(&mut data, PARTS, LIST);
    relative(&mut data, LIST, FIRST);
    relative(&mut data, LIST + 4, SECOND);
    relative(&mut data, SPLIT_AT + 0x5c, MESHES[0]);
    relative(&mut data, SPLIT_AT + 0x60, MESHES[1]);
    // One blended position, then two that follow bone 2 alone.
    bytes(&mut data, FIRST + 4, &[0, 1, 0, 1, 0xff, 0xff]);
    bytes(&mut data, FIRST + 10, &[0, 2, 2, 0xff, 0xff, 0xff]);
    bytes(
        &mut data,
        FIRST + 16,
        &[0x18, 0, 0x08, 0, 0x20, 0, 0, 0, 0x1f, 0xff, 0, 0],
    );
    // A single run leaves two bytes of padding before the weights.
    bytes(&mut data, SECOND + 4, &[0, 2, 1, 0xff, 0xff, 0xff]);
    bytes(&mut data, SECOND + 12, &[0x20, 0, 0, 0, 0x20, 0, 0, 0]);
    for (bone, (parent, translation)) in [
        (u16::MAX, [0.0f32, 1.0, 0.0]),
        (0, [2.0, 0.0, 0.0]),
        (1, [0.0, 0.5, -1.0]),
    ]
    .into_iter()
    .enumerate()
    {
        bytes(&mut data, BONES + bone * 8, &u16::to_be_bytes(parent));
        for (lane, value) in translation.into_iter().chain([1.0]).enumerate() {
            word(
                &mut data,
                JOINTS + bone * 16 + lane * 4,
                f32::to_bits(value),
            );
        }
    }
    data
}

fn open(data: Vec<u8>) -> Result<(Edb, Skin)> {
    let edb = Edb::parse(data)?;
    let skin = edb
        .skin(0x0d00_00c1, super::super::Budget { skins: 4, bones: 8 })?
        .expect("fixture skin");
    Ok((edb, skin))
}

fn parts(data: Vec<u8>, budget: PartBudget) -> Result<Vec<Part>> {
    let (edb, skin) = open(data)?;
    edb.skin_parts(&skin, budget)
}

#[test]
fn every_position_of_every_mesh_leaf_gets_its_bones() {
    let parts = parts(fixture(), PartBudget::default()).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!((parts[0].group, parts[1].group), (Group::At68, Group::At78));
    assert_eq!((parts[0].word_8_raw, parts[0].word_10_raw), (7, u32::MAX));
    assert_eq!((parts[0].entity_index, parts[0].entity_type), (0, SPLIT));
    assert!(parts[1].bindings.is_empty());

    let [first, second] = parts[0].bindings.as_slice() else {
        panic!("one binding for each leaf")
    };
    assert_eq!([first.mesh_address, second.mesh_address], MESHES);
    assert_eq!((first.runs, second.runs), (2, 1));
    assert_eq!(first.influences[0].bones, [0, 1]);
    assert_eq!(first.influences[0].weights(), [0.75, 0.25]);
    assert_eq!(first.influences[1].bones, [2, 2]);
    assert_eq!(first.influences[2].weights_raw, [0x1fff, 0]);
    assert_eq!(second.influences.len(), 2);
    assert_eq!(second.influences[1].bones, [1, 1]);
}

#[test]
fn bind_joints_add_translations_down_the_hierarchy() {
    let (edb, skin) = open(fixture()).unwrap();
    assert_eq!(
        skin.bind_joints(&edb, 8).unwrap(),
        [[0., 1., 0.], [2., 1., 0.], [2., 1.5, -1.]]
    );
    assert!(skin.bind_joints(&edb, 2).is_err());

    let mut data = fixture();
    bytes(&mut data, BONES + 8, &[0, 2]); // parent stored after its child
    let (edb, skin) = open(data).unwrap();
    assert!(skin.bind_joints(&edb, 8).is_err());
}

#[test]
fn malformed_or_oversized_parts_are_errors() {
    for (at, value) in [
        (PARTS + 0xc, 0x8200_0002),     // entity outside the directory
        (PARTS, 0),                     // counted list without a pointer
        (LIST, 0),                      // absent binding
        (BODY + 0x6c, 0),               // counted parts without a list
        (BODY + 0x68, u32::MAX),        // part count beyond the budget
        (PARTS + 4, 1),                 // fewer bindings than meshes
        (MESHES[0], 0x607),             // leaf that is not a mesh
        (MESHES[0] + 0xa8, 4),          // runs stop short of the positions
        (MESHES[0] + 0xa8, 2),          // runs pass the positions
        (FIRST, 2),                     // weights inside their own offset
        (FIRST, 15),                    // misaligned weights
        (FIRST + 4, 0x0001_0003),       // bone outside the skeleton
        (FIRST + 8, 0x02ff_0002),       // third bone
        (FIRST + 16, 0x1000_0800),      // weights that do not add up to one
        (FIRST + 20, 0x1000_1000),      // second weight without a second bone
        (SECOND + 8, 0xffff_0001),      // nonzero padding
        (SPLIT_AT + 0x54, 0x00ff_ffff), // child count beyond the budget
    ] {
        let mut data = fixture();
        word(&mut data, at, value);
        assert!(
            parts(data, PartBudget::default()).is_err(),
            "{at:#x}={value:#x}"
        );
    }
    let mut data = fixture();
    relative(&mut data, SPLIT_AT + 0x60, MESHES[0]); // the same leaf twice
    assert!(parts(data, PartBudget::default()).is_err());
    for budget in [
        PartBudget {
            meshes: 1,
            ..PartBudget::default()
        },
        PartBudget {
            positions: 4,
            ..PartBudget::default()
        },
    ] {
        assert!(parts(fixture(), budget).is_err());
    }
}

#[test]
fn a_skin_without_parts_reads_no_list() {
    let mut data = fixture();
    word(&mut data, BODY + 0x68, 0);
    word(&mut data, BODY + 0x78, 0);
    word(&mut data, BODY + 0x6c, 0);
    assert!(parts(data, PartBudget::default()).unwrap().is_empty());
}
