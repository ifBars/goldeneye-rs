use super::*;
use crate::frontend_script::read_at;

/// An authored script: 90 frames at 30 per second, then the given records.
fn script(records: &[(u8, i16, &[u32])]) -> Vec<u8> {
    let mut data = vec![0; 0x44];
    data[..4].copy_from_slice(&0x300u32.to_be_bytes());
    data[4..8].copy_from_slice(&90u32.to_be_bytes());
    data[12..16].copy_from_slice(&30f32.to_be_bytes());
    for (opcode, start, words) in records {
        data.extend([*opcode, 12 + 4 * words.len() as u8, 0, 0]);
        data.extend(start.to_be_bytes());
        data.extend([0; 6]);
        for word in *words {
            data.extend(word.to_be_bytes());
        }
    }
    data.extend([0x12, 0, 0, 0, 0, 0, 0, 0]);
    data
}

fn read(records: &[(u8, i16, &[u32])]) -> TriggerSequence {
    TriggerSequence::from_script(read_at(&script(records), 0).unwrap(), 16).unwrap()
}

#[test]
fn message_commands_keep_their_frame_message_and_selector() {
    let sequence = read(&[
        (0x0b, 4, &[0x1600_01a6, 0x4108_0022, 0x4901_0000]),
        (0x07, 5, &[0x1600_0060, 0x4108_0022, 0x4901_0000]),
        (0x0b, 40, &[0x1600_0060, 0, 0x4108_0022, 0x4901_0008]),
    ]);
    assert_eq!(sequence.duration_frames, 90);
    assert_eq!(sequence.frames_per_second, 30.0);
    assert_eq!(sequence.unread_commands, 0);
    assert_eq!(
        sequence.messages,
        [SequenceMessage {
            frame: 40,
            message: 0x4108_0022,
            selector: 0x4901_0008
        }]
    );
}

#[test]
fn unrecognised_operands_are_counted_and_never_guessed() {
    let sequence = read(&[
        (0x0b, 1, &[0x1600_0060]),
        (0x0b, 2, &[0x1600_0060, 0x4108_0022]),
        (
            0x0b,
            3,
            &[0x1600_0060, 0x4108_0022, 0x4108_0021, 0x4901_0000],
        ),
    ]);
    assert!(sequence.messages.is_empty());
    assert_eq!(sequence.unread_commands, 3);
}

#[test]
fn hold_commands_keep_their_frame_and_resource() {
    let sequence = read(&[
        (0x0b, 9, &[0x1600_0054, 1, 0x4200_0033]),
        (0x0b, 12, &[0x1600_0054, 1]),
    ]);
    assert_eq!(
        sequence.holds,
        [SequenceHold {
            frame: 9,
            resource: 0x4200_0033
        }]
    );
    assert_eq!((sequence.messages.len(), sequence.unread_commands), (0, 1));
}

#[test]
fn a_sequence_without_a_rate_is_rejected() {
    let mut data = script(&[]);
    data[12..16].fill(0);
    assert!(TriggerSequence::from_script(read_at(&data, 0).unwrap(), 16).is_err());
}
