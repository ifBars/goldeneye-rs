use super::*;

#[test]
fn callers_address_different_fields_with_the_same_stride_and_bound() {
    assert_eq!(Caller::SessionSetup.profile_name_offset(0), Some(0x164));
    assert_eq!(Caller::AlternateSetup.profile_name_offset(0), Some(0x380));
    assert_eq!(Caller::AlternateSetup.profile_name_offset(3), Some(0x1430));
    for caller in [Caller::SessionSetup, Caller::AlternateSetup] {
        assert_eq!(caller.profile_name_offset(4), None);
        assert_eq!(caller.profile_name_offset(u32::MAX), None);
    }
}

#[test]
fn unknown_empty_and_default_do_not_collapse_into_the_same_case() {
    let caller = Caller::AlternateSetup;
    let fallback = [0x46];
    let name = [0x517, 0x41];
    assert_eq!(
        select(caller, 0, &fallback, ProfileName::Unavailable).unwrap(),
        Selection::PendingProfileName
    );
    assert_eq!(
        select(caller, 0, &fallback, ProfileName::Captured(&[])).unwrap(),
        Selection::ProfileOverride(&[])
    );
    assert_eq!(
        select(caller, 3, &fallback, ProfileName::Captured(&name)).unwrap(),
        Selection::ProfileOverride(&name)
    );
    assert_eq!(
        select(caller, 4, &fallback, ProfileName::Unavailable).unwrap(),
        Selection::CallerDefault(&fallback)
    );
}

#[test]
fn validates_only_the_reached_string() {
    let caller = Caller::SessionSetup;
    assert!(select(caller, 0, &[], ProfileName::Captured(&[0, 0x41])).is_err());
    assert!(select(caller, 4, &[0], ProfileName::Unavailable).is_err());
    assert!(select(caller, 4, &[], ProfileName::Captured(&[0])).is_ok());
    let too_long = vec![0x41; usize::from(u16::MAX) + 1];
    assert!(select(caller, 0, &[], ProfileName::Captured(&too_long)).is_err());
}
