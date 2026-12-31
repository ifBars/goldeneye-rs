use super::*;

/// A record of the opcode that plays `clips`: file, animation and key.
fn play(clips: &[(u32, u32, f32)]) -> Command {
    let mut bytes = vec![0; 0x1c];
    bytes[0x10] = clips.len() as u8;
    for &(file, animation, key) in clips {
        bytes.extend(file.to_be_bytes());
        bytes.extend(animation.to_be_bytes());
        bytes.extend(key.to_bits().to_be_bytes());
        bytes.extend([0, 0, 0, 20]);
    }
    command(2, bytes)
}

fn command(opcode: u8, bytes_raw: Vec<u8>) -> Command {
    Command {
        address: 0,
        opcode,
        next_bytes: 0,
        previous_bytes: 0,
        flags_raw: 0,
        start: 0,
        duration: 0,
        bytes_raw,
    }
}

#[test]
fn an_action_plays_its_first_records_clips_in_key_order() {
    let own = u32::MAX;
    let commands = [
        command(EVENT_OPCODE, vec![0; 0x10]),
        play(&[(own, 3, 1.), (own, 1, 0.), (own, 2, 0.7)]),
        play(&[(own, 9, 0.)]),
    ];
    let clips = clips(&commands).unwrap();
    let found: Vec<_> = clips
        .iter()
        .map(|clip| (clip.animation, clip.key))
        .collect();
    assert_eq!(found, [(1, 0.), (2, 0.7), (3, 1.)]);
}

#[test]
fn clips_elsewhere_or_missing_are_errors() {
    assert!(clips(&[play(&[(0x0102_0017, 1, 0.)])]).is_err());
    assert!(clips(&[play(&[(u32::MAX, 1, f32::NAN)])]).is_err());
    assert!(clips(&[play(&[])]).is_err());
    assert!(clips(&[command(EVENT_OPCODE, vec![0; 0x10])]).is_err());
}

const EVENT_OPCODE: u8 = 0x0b;
