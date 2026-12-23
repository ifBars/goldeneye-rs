use super::*;
use crate::supplied_data::{Data, Identity};

const BASE: u32 = 0x3000;

#[test]
fn a_row_is_read_at_its_stride_and_a_short_window_fails() {
    // Two authored rows: word value = its own index.
    let bytes: Vec<u8> = (0..36_u32).flat_map(u32::to_be_bytes).collect();
    let supplied = SuppliedData::initialize(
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
    );
    let row = supplied.control_preset_at(BASE, 1).unwrap();
    assert_eq!(row[0], 18);
    assert_eq!(row[17], 35);
    assert!(supplied.control_preset_at(BASE, 2).is_err());
    assert!(supplied.control_preset_at(BASE, CONTROL_PRESETS).is_err());
}
