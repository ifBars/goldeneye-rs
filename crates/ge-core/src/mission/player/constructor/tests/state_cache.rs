use super::*;

fn owner() -> (Shared, Lease) {
    let mut shared = Shared::from_boot();
    let lease = shared
        .acquire(
            PlayerId::new(21).unwrap(),
            Budget {
                native_bytes: 63_680,
                leases: 4,
            },
            || Ok(()),
        )
        .unwrap();
    (shared, lease)
}

#[test]
fn reset_zeroes_the_whole_payload_then_writes_each_row_sentinel() {
    let (mut shared, lease) = owner();
    shared.clear_preload_raw_flag(lease, 0).unwrap();
    let before = shared.allocation(Kind::Array64).unwrap();
    assert_eq!(before.known_payload_bytes(), 0);
    let header = (before.header_word(0), before.header_word(4));
    shared.reset_player_state_cache(lease).unwrap();
    let cache = shared.allocation(Kind::Array64).unwrap();
    assert_eq!(cache.known_payload_bytes(), 64 * 0x36c);
    for row in 0..64 {
        let at = row * 0x36c;
        assert_eq!(cache.payload_byte(at).unwrap(), Some(0));
        assert_eq!(cache.payload_byte(at + 1).unwrap(), Some(0xff));
        assert_eq!(cache.payload_byte(at + 2).unwrap(), Some(0));
    }
    assert_eq!((cache.header_word(0), cache.header_word(4)), header);
    // The other allocations keep only their own earlier writes.
    assert_eq!(
        shared.allocation(Kind::Raw).unwrap().known_payload_bytes(),
        1
    );
    assert_eq!(
        shared
            .allocation(Kind::Array34)
            .unwrap()
            .known_payload_bytes(),
        0
    );
}

#[test]
fn a_foreign_lease_cannot_reset_the_state_cache() {
    let (mut shared, lease) = owner();
    shared.release(lease, || Ok(())).unwrap();
    assert!(shared.reset_player_state_cache(lease).is_err());
}
