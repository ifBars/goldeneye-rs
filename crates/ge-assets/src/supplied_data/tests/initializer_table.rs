use super::*;
use crate::supplied_data::{Identity, SuppliedData};

const BASE: u32 = 0x2000;

fn supplied(words: &[u32]) -> SuppliedData {
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    SuppliedData::initialize(
        Data {
            address: BASE,
            bytes: bytes.into_boxed_slice(),
        },
        Identity {
            game_id: "TEST00".into(),
            revision: 0,
            main_dol_partition_offset: 0,
            dol_bytes: 0,
            dol_sha256: "a".repeat(64),
            data_section_index: 0,
            data_virtual_address: BASE,
            data_bytes: 0,
            data_sha256: "b".repeat(64),
        },
    )
}

#[test]
fn keys_starts_and_counts_are_read_at_their_own_offsets() {
    // Synthetic record: 0x98 bytes of poison, 14 keys, 5 starts, 5 counts.
    let mut words = vec![0xdead_beef; 0x98 / 4];
    words.extend((0..14).map(|i| 0x5100_0000 + i));
    words.extend([0, 2, 4, 6, 8]);
    words.extend([1, 0, 3, 2, 5]);
    let table = supplied(&words).initializer_table_at(BASE);
    assert_eq!(table.key(0).unwrap(), 0x5100_0000);
    assert_eq!(table.key(13).unwrap(), 0x5100_000d);
    assert_eq!(table.start(4).unwrap(), 8);
    assert_eq!(table.count(1).unwrap(), 0);
    assert_eq!(table.count(4).unwrap(), 5);
    assert!(table.key(14).is_err());
    assert!(table.start(5).is_err());
    assert!(table.count(5).is_err());
}

#[test]
fn reads_are_lazy_and_a_short_window_fails_only_when_reached() {
    let mut words = vec![0; 0x98 / 4];
    words.push(0x5100_0001);
    let table = supplied(&words).initializer_table_at(BASE);
    assert_eq!(table.key(0).unwrap(), 0x5100_0001);
    assert!(table.key(1).is_err());
    assert!(table.count(0).is_err());
}
