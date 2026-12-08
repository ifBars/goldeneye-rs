use super::*;

#[test]
fn fresh_profile_preserves_localized_empty_and_lookup_miss() {
    for (lookup, expected) in [
        (None, "Player"),
        (Some("Authored"), "Authored"),
        (Some(""), ""),
    ] {
        assert_eq!(
            FreshCampaignProfile::from_lookup(lookup).unwrap().name(),
            expected.encode_utf16().collect::<Vec<_>>()
        );
    }
}

#[test]
fn fresh_profile_requires_terminator_space_in_code_units() {
    assert!(FreshCampaignProfile::from_lookup(Some("abcdefghijklm😀")).is_ok());
    assert!(FreshCampaignProfile::from_lookup(Some("abcdefghijklmn😀")).is_err());
    assert!(FreshCampaignProfile::from_lookup(Some("a\0b")).is_err());
}
