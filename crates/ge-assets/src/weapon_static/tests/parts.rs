use super::*;

const TRACKS: usize = 0x200;
const BUNDLE: usize = 0x240;
const KEYS_AT: usize = 0x280;

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

/// A script at 0 of three records: a part that slides, a nested script that is
/// not a part, and the end.
fn script(file: u32) -> Vec<u8> {
    let mut data = vec![0; 0x300];
    word(&mut data, 0, 0x300);
    word(&mut data, 4, 20);
    word(&mut data, 0xc, 30f32.to_bits());
    word(&mut data, 0x34, (TRACKS - 0x34) as u32);
    for (at, opcode, parent) in [(0x44, 3, 0xff), (0x5c, 4, 0)] {
        data[at] = opcode;
        data[at + 1] = 24;
        data[at + 5] = 2; // starts at frame two
        data[at + 10] = 6;
        data[at + 11] = parent;
        word(&mut data, at + 12, 0x1500_00cd);
        word(&mut data, at + 16, file);
        word(&mut data, at + 20, 0x8200_0022);
    }
    data[0x74] = 0x12;
    word(&mut data, TRACKS, (BUNDLE - TRACKS) as u32);
    word(&mut data, BUNDLE + 4, TRANSLATION);
    data[BUNDLE + 13] = 2;
    word(
        &mut data,
        BUNDLE + 16,
        (KEYS_AT as i32 - (BUNDLE as i32 + 16)) as u32,
    );
    for (index, value) in [0f32, 1., 2., 3., 10., 4., 5., 6.].into_iter().enumerate() {
        word(&mut data, KEYS_AT + index * 4, value.to_bits());
    }
    data
}

fn parts(file: u32) -> Result<GunScript> {
    let data = script(file);
    read(crate::frontend_script::read_at(&data, 0)?)
}

#[test]
fn a_script_lists_its_parts_and_their_keys() {
    let script = parts(u32::MAX).unwrap();
    assert_eq!((script.frames_per_second, script.frames), (30., 20));
    let key = |time, value| Key { time, value };
    assert_eq!(
        script.parts,
        [GunPart {
            mesh: 0x8200_0022,
            tag: Some(0x1500_00cd),
            slot: 6,
            parent: None,
            start: 2,
            position: vec![key(0., [1., 2., 3.]), key(10., [4., 5., 6.])],
            turn: Vec::new(),
            scale: Vec::new(),
        }]
    );
}

#[test]
fn parts_in_other_files_are_errors() {
    assert!(parts(0x0109_0001).is_err());
}
