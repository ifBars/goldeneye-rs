use super::{
    Name, NameError,
    record::{Field, OWNER_PREFIX},
};
use crate::input::ProfileControlFloats;

fn name(text: &str) -> Name {
    Name::new(text).unwrap()
}

#[test]
fn name_leaves_room_for_the_terminator_in_code_units() {
    assert_eq!(name("").units(), &[] as &[u16]);
    assert!(Name::new("abcdefghijklm😀").is_ok());
    assert_eq!(Name::new("abcdefghijklmn😀"), Err(NameError::TooLong));
    assert_eq!(Name::new("a\0b"), Err(NameError::EmbeddedTerminator));
    assert_eq!(name("Zoë").to_string(), "Zoë");
}

#[test]
fn record_offsets_agree_with_the_owner_offsets_the_readers_use() {
    assert_eq!(
        Field::ControlFloats.owner_offset(0),
        Some(ProfileControlFloats::BASE as u32)
    );
    assert_eq!(Field::AutoCentre.owner_offset(0), Some(0x155));
    assert_eq!(Field::AimOption.owner_offset(0), Some(0x15c));
    assert_eq!(Field::AimedByte.owner_offset(0), Some(0x15e));
    assert_eq!(Field::UnaimedByte.owner_offset(0), Some(0x15f));
    assert_eq!(
        Field::Name.owner_offset(3),
        Some(OWNER_PREFIX + 3 * 0x590 + 0x7c)
    );
    for field in Field::ALL {
        assert_eq!(field.owner_offset(4), None);
    }
}
