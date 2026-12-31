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
        sequence.commands,
        [SequenceCommand {
            frame: 40,
            action: SequenceAction::Message {
                message: 0x4108_0022,
                selector: 0x4901_0008
            }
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
    assert!(sequence.commands.is_empty());
    assert_eq!(sequence.unread_commands, 3);
}

#[test]
fn waits_keep_their_place_and_what_they_wait_for() {
    let seconds = |value: f32| value.to_bits();
    let sequence = read(&[
        (0x0b, 1, &[0x1600_0004, 0, u32::MAX]),
        (0x0b, 2, &[0x1600_0004, 0, 0x4108_0022]),
        (0x0b, 3, &[0x1600_0054, 1, 0x4200_0033]),
        (0x0b, 4, &[0x1600_0007]),
        (0x0b, 5, &[0x1600_0008]),
        (0x0b, 6, &[0x1600_003a, 0, 7]),
        (0x0b, 7, &[0x1600_003b, 0, seconds(1.5)]),
        (0x0b, 8, &[0x1600_0070, 0, seconds(0.), seconds(2.)]),
        (0x0b, 9, &[0x1600_0005]),
        (0x0b, 10, &[0x1600_0017]),
        (0x0b, 11, &[0x1600_000a]),
    ]);
    let expected = [
        Wait::AnyMessage,
        Wait::Message(0x4108_0022),
        Wait::Resource(0x4200_0033),
        Wait::Code(0x10),
        Wait::Code(0x11),
        Wait::Shot(7),
        Wait::Seconds(1.5),
        Wait::RandomSeconds([0., 2.]),
        Wait::Forever,
    ]
    .map(SequenceAction::Wait)
    .into_iter()
    .chain([SequenceAction::Restart, SequenceAction::Segment]);
    let expected: Vec<_> = (1..)
        .zip(expected)
        .map(|(frame, action)| SequenceCommand { frame, action })
        .collect();
    assert_eq!(sequence.commands, expected);
    assert_eq!(sequence.unread_commands, 0);
}

#[test]
fn waits_with_unknown_operands_are_counted() {
    let sequence = read(&[
        (0x0b, 1, &[0x1600_0054, 1]),
        (0x0b, 2, &[0x1600_0004, 0, 5]),
        (0x0b, 3, &[0x1600_003b, 0, 30]),
        (0x0b, 4, &[0x1600_0070, 0, 1f32.to_bits()]),
    ]);
    assert_eq!((sequence.commands.len(), sequence.unread_commands), (0, 4));
}

#[test]
fn a_sequence_without_a_rate_is_rejected() {
    let mut data = script(&[]);
    data[12..16].fill(0);
    assert!(TriggerSequence::from_script(read_at(&data, 0).unwrap(), 16).is_err());
}
