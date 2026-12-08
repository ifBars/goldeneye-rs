use super::*;

fn word(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
fn fixture() -> Vec<u8> {
    super::super::super::tests::fixture()
}
fn resident(edb: &Edb) -> LiveBody<'_> {
    match edb.base_animation_body(0).unwrap() {
        BodyState::Resident(body) => body,
        _ => panic!("fixture body is resident"),
    }
}

#[test]
fn scalar_facts_are_raw_and_each_reader_touches_only_its_own_field() {
    let mut data = fixture();
    // Body is at 0x180.
    word(&mut data, 0x190, 0x0700_1234);
    data[0x19a..0x19c].copy_from_slice(&0x0abc_u16.to_be_bytes());
    word(&mut data, 0x1a8, 0x0100_0010);
    word(&mut data, 0x1ac, 0x7fc0_0001);
    word(&mut data, 0x200, 0x55);
    for (at, bits) in [
        (0x20c, 0x8000_0000),
        (0x210, 0x7fc0_0123),
        (0x214, 0x3f80_0000),
    ] {
        word(&mut data, at, bits);
    }
    let edb = Edb::parse(data).unwrap();
    let body = resident(&edb);
    assert_eq!(body.format_word().unwrap(), 0x0700_1234);
    assert_eq!(body.self_index().unwrap(), 0x0abc);
    assert_eq!(body.alternate_wrapper().unwrap(), 0x0100_0010);
    assert_eq!(body.alternate_reference().unwrap(), 0x7fc0_0001);
    assert_eq!(body.auxiliary_word().unwrap(), 0x55);
    assert_eq!(
        body.root_bias_bits().unwrap(),
        [0x8000_0000, 0x7fc0_0123, 0x3f80_0000]
    );
}

#[test]
fn a_field_beyond_the_logical_base_is_an_error_while_earlier_fields_stay_readable() {
    let mut data = fixture();
    // Base ends inside the body: frame count (+0xe) is resident, +0x10 is not.
    word(&mut data, 0x18, 0x190);
    let edb = Edb::parse(data).unwrap();
    let body = resident(&edb);
    assert_eq!(body.frame_count().unwrap(), 7);
    assert!(body.format_word().is_err());
    assert!(body.root_bias_bits().is_err());
    assert!(body.layout().is_err());
}

#[test]
fn layout_checks_mask_population_and_rotation_bounds_without_reading_the_payload() {
    let edb = Edb::parse(fixture()).unwrap();
    let layout = resident(&edb).layout().unwrap();
    assert_eq!(
        layout,
        AnimationLayout {
            frame_count: 7,
            rotation_channels: 4,
            translation_channels: 2,
            auxiliary_channels: 1,
            translation_mask: [9, 0, 0, 0],
        }
    );
    // Declared channel count disagrees with the mask.
    let mut data = fixture();
    data[0x195] = 3;
    let edb = Edb::parse(data).unwrap();
    assert!(resident(&edb).layout().is_err());
    // A translation bone at or beyond the rotation count.
    let mut data = fixture();
    word(&mut data, 0x1e0, 0x11);
    let edb = Edb::parse(data).unwrap();
    assert!(resident(&edb).layout().is_err());
    // More than the representable rotation channels.
    let mut data = fixture();
    data[0x194] = 129;
    let edb = Edb::parse(data).unwrap();
    assert!(resident(&edb).layout().is_err());
}

#[test]
fn descriptor_skin_reference_and_payload_come_from_the_same_resident_animation() {
    let edb = Edb::parse(fixture()).unwrap();
    let body = resident(&edb);
    assert_eq!(body.skin_reference_raw().unwrap(), 0xdead_beef);
    assert_eq!(body.payload().unwrap(), &[0x12, 0x34, 0xab, 0xcd]);
}

#[test]
fn a_payload_in_the_cached_tail_is_not_resident() {
    let mut data = fixture();
    // The descriptor, body and header stay in the base; the payload does not.
    word(&mut data, 0x18, 0x280);
    let edb = Edb::parse(data).unwrap();
    let body = resident(&edb);
    assert!(body.skin_reference_raw().is_ok());
    assert!(body.payload().is_err());
    // A span that overruns the retained file is also an error.
    let mut data = fixture();
    word(&mut data, 0xf8, 0x1000);
    let edb = Edb::parse(data).unwrap();
    assert!(resident(&edb).payload().is_err());
}

#[test]
fn hand_built_bodies_without_a_descriptor_cannot_answer_descriptor_facts() {
    let data = vec![0; 0x100];
    let body = LiveBody {
        data: &data,
        address: 0,
        descriptor: 0,
    };
    assert!(body.skin_reference_raw().is_err());
    assert!(body.payload().is_err());
}
