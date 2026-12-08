use super::*;

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn relative(data: &mut [u8], field: usize, target: usize) {
    word(data, field, (target as i32 - field as i32) as u32);
}

const DIRECTORY: usize = 0x140;
const PROGRAM: usize = 0x200;

/// Synthetic map with a three-entry script directory: a two-state program,
/// a zero entry and a truncated program.
fn fixture() -> (Vec<u8>, Table) {
    let mut bytes = vec![0; 0x400];
    let maps = Table {
        name: "maps",
        count: 1,
        hash_size_raw: 1,
        offset: 0x20,
    };
    word(&mut bytes, 0x20, 0x0500_00a5);
    word(&mut bytes, 0x28, 0x80);
    word(&mut bytes, 0x80, 0x500);
    relative(&mut bytes, 0xd8, 0x100);
    relative(&mut bytes, 0x108, DIRECTORY);
    relative(&mut bytes, DIRECTORY, PROGRAM);
    word(&mut bytes, DIRECTORY + 4, 0x0000_0007);
    word(&mut bytes, DIRECTORY + 12, 0xdead_0001);
    relative(&mut bytes, DIRECTORY + 16, 0x3f0);
    // Program header.
    word(&mut bytes, PROGRAM, 0x1234_5678);
    bytes[PROGRAM + 4..PROGRAM + 0x24].fill(0xff);
    bytes[PROGRAM + 5] = 1;
    bytes[PROGRAM + 9] = 0;
    bytes[PROGRAM + 0x24..PROGRAM + 0x26].copy_from_slice(&2u16.to_be_bytes());
    bytes[PROGRAM + 0x26..PROGRAM + 0x2c].copy_from_slice(b"abcdef");
    bytes[PROGRAM + 0x2c] = 9;
    bytes[PROGRAM + 0x2d] = 26;
    bytes[PROGRAM + 0x2e] = 24;
    bytes[PROGRAM + 0x2f] = 2;
    bytes[PROGRAM + 0x30] = PROGRAM_VERSION;
    bytes[PROGRAM + 0x31..PROGRAM + 0x34].copy_from_slice(&[1, 2, 3]);
    let state = PROGRAM + 0x34;
    bytes[state..state + 2].copy_from_slice(&1u16.to_be_bytes());
    bytes[state + 2..state + 4].copy_from_slice(&0xbeefu16.to_be_bytes());
    bytes[state + 4..state + 8].copy_from_slice(b"Stat");
    bytes[state + 0xf] = 1;
    bytes[state + 0x10] = 4;
    bytes[state + 0x11] = 5;
    bytes[state + 0x12] = 0x18;
    bytes[state + 0x13] = 0xff;
    let code = state + 2 * STATE_BYTES;
    bytes[code..code + 4].copy_from_slice(&[0x43, 0, 0, 0x0f]);
    word(&mut bytes, code + 4, 0x4108_0022);
    word(&mut bytes, code + 8, 2);
    bytes[code + 12] = 0x17;
    (bytes, maps)
}

fn budget() -> Budget {
    Budget {
        maps: 1,
        rows: 1,
        types: 1,
        scripts: 4,
    }
}

#[test]
fn program_header_states_and_code_keep_raw_fields() {
    let (bytes, maps) = fixture();
    let directory = directory(&bytes, &maps, 0x8500_0000, budget())
        .unwrap()
        .unwrap();
    assert_eq!(directory.address(), DIRECTORY);
    let program = directory.program(0).unwrap().unwrap();
    assert_eq!(program.address, PROGRAM);
    assert_eq!(program.directory_word_raw, 7);
    assert_eq!(program.word0_raw, 0x1234_5678);
    assert_eq!(program.event_states[1], 1);
    assert_eq!(program.event_states[5], 0);
    assert_eq!(program.event_states[0], 0xff);
    assert_eq!(&program.tag_raw, b"abcdef");
    assert_eq!(
        (
            program.byte2c_raw,
            program.variable_count,
            program.global_count
        ),
        (9, 26, 24)
    );
    assert_eq!(program.version, PROGRAM_VERSION);
    assert_eq!(program.tail_raw, [1, 2, 3]);
    assert_eq!(program.states.len(), 2);
    let first = program.states[0];
    assert_eq!((first.entry, first.word2_raw), (1, 0xbeef));
    assert_eq!(&first.name_raw[..4], b"Stat");
    assert_eq!(
        (first.immediate_raw, first.thread_flag_raw, first.byte11_raw),
        (1, 4, 5)
    );
    assert_eq!(first.argument_vars, [0x18, 0xff]);
    assert_eq!(
        program.instructions,
        [
            Instruction {
                op: 0x43,
                b1: 0,
                b2: 0,
                b3: 0x0f,
                w4: 0x4108_0022,
                w8: 2,
            },
            Instruction {
                op: 0x17,
                b1: 0,
                b2: 0,
                b3: 0,
                w4: 0,
                w8: 0,
            },
        ]
    );
}

#[test]
fn zero_entry_is_absent_and_truncated_program_fails() {
    let (bytes, maps) = fixture();
    let directory = directory(&bytes, &maps, 0x8500_0000, budget())
        .unwrap()
        .unwrap();
    // Entry 1 has offset zero even though its second word is set.
    assert_eq!(directory.program(1).unwrap(), None);
    assert!(directory.program(2).is_err());
    assert!(directory.program(5).is_err());
}

#[test]
fn missing_map_and_absent_directory() {
    let (mut bytes, maps) = fixture();
    assert!(
        directory(&bytes, &maps, 0x8500_0001, budget())
            .unwrap()
            .is_none()
    );
    word(&mut bytes, 0x108, 0);
    assert!(directory(&bytes, &maps, 0x8500_0000, budget()).is_err());
}
