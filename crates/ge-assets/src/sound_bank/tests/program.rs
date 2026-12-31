use super::*;

const RECORD: usize = 0x920;
const SECOND_PAIR: usize = 0x908;

/// The first sound gets a program with a wave layer and a nested layer.
fn programmed(nested: impl Fn(&mut [u8], usize)) -> Vec<u8> {
    let mut bytes = fixture();
    bytes.splice(PARAMETERS..PARAMETERS, [0; 0x60]);
    // Pointers past the insertion moved with it.
    let (parameters, second, audio) = (0x910, 0x950, AUDIO + 0x60);
    let length = bytes.len() as u32;
    bytes[12..16].copy_from_slice(&length.to_le_bytes());
    be(&mut bytes, 0x850, audio as u32);
    relative(&mut bytes, PAIR, parameters);
    relative(&mut bytes, SOUND + 4, RECORD + 0x10);
    let record = RECORD + 0x10;
    be(&mut bytes, record, POSITIONED_WORD);
    bytes[record + 0x1a] = (-43_i8) as u8;
    bytes[record + 0x1d] = 80;
    bytes[record + 0x1e] = 5 << 3 | 7;
    bytes[record + 0x20] = 66;
    bytes[SOUND + 12] = 2;
    bytes[parameters + 2..parameters + 6].copy_from_slice(&[0, 1, 0, 3]);
    bytes[parameters + 6..parameters + 10].copy_from_slice(&[1, 2, 3, 4]);
    bytes[parameters + 10..parameters + 15].copy_from_slice(&[9, 0x10, 0xfb, 2, 1]);
    bytes[parameters + 0x10..parameters + 0x12].copy_from_slice(&[70, 5]);
    relative(&mut bytes, SECOND_PAIR, second);
    bytes[second + 0xb] = 0x02;
    nested(&mut bytes, SECOND_PAIR + 4);
    bytes
}

const POSITIONED_WORD: u32 = 0x0100_0000;

fn first_program(bytes: &[u8]) -> Program<'_> {
    let bank = Bank::read(bytes, BANK, Budget::default()).unwrap();
    bank.sound(0).unwrap().program().unwrap()
}

#[test]
fn program_and_layer_fields_keep_their_source_units() {
    let bytes = programmed(|b, field| relative(b, field, SOUND + 16));
    let program = first_program(&bytes);
    assert!(program.positioned());
    assert_eq!((program.falloff_shape, program.volume), (-43, 80));
    assert_eq!((program.pick_mode, program.chance), (5, 66));
    let layer = &program.layers[0];
    assert_eq!((layer.delay, layer.band), ([1, 3], Some([1, 2, 3, 4])));
    assert_eq!((layer.weight, layer.pitch, layer.pitch_random), (9, -5, 2));
    assert_eq!(layer.channel_volumes, [[70, 5]]);
    assert!(matches!(layer.source, LayerSource::Wave(wave) if wave.index() == 1));
}

#[test]
fn a_nested_sound_is_found_by_row_or_by_hash() {
    for bytes in [
        programmed(|b, field| relative(b, field, SOUND + 16)),
        programmed(|b, field| be(b, field, 0x1000_0002)),
    ] {
        let layer = &first_program(&bytes).layers[1];
        assert!(layer.band.is_none() && layer.channel_volumes.is_empty());
        assert!(matches!(layer.source, LayerSource::Sound(sound) if sound.index() == 1));
    }
    let bytes = programmed(|b, field| be(b, field, 0x7000_0000));
    let bank = Bank::read(&bytes, BANK, Budget::default()).unwrap();
    assert!(bank.sound(0).unwrap().program().is_err());
}

#[test]
fn a_layer_may_name_a_stream_that_is_not_in_the_bank() {
    let mut bytes = programmed(|b, field| relative(b, field, SOUND + 16));
    // The first layer's reference now leads to a stream's record.
    let record = RECORD + 0x40;
    be(&mut bytes, record, 0x2d40_21c5);
    relative(&mut bytes, PAIR + 4, record);
    let layer = &first_program(&bytes).layers[0];
    assert!(matches!(layer.source, LayerSource::Stream(0x2d40_21c5)));
}
