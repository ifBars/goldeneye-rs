use super::*;

/// Authored row: distinct words so a wrong source or destination shows.
fn row() -> [u32; PRESET_WORDS] {
    let mut row: [u32; PRESET_WORDS] = core::array::from_fn(|i| (10.0 + i as f32).to_bits());
    row[6] = 0x0203_0405;
    row[7] = 0x0600_0000;
    row
}

fn devices(extension: u32) -> ControllerDevices {
    ControllerDevices {
        manager_present: true,
        gamecube_connected: false,
        gamecube_exclusion: None,
        remote_extension: extension,
    }
}

#[test]
fn preset_row_lands_on_its_record_fields() {
    let record = ControlRecord::boot_default(&row());
    assert_eq!(record.word(0).unwrap(), BOOT_PRESET);
    for (offset, lane) in [
        (0x60, 0),
        (0x0c, 1),
        (0x10, 2),
        (0x34, 3),
        (0x38, 4),
        (0x5c, 5),
        (0x04, 8),
        (0x08, 9),
        (0x14, 10),
        (0x18, 11),
        (0x54, 12),
        (0x2c, 13),
        (0x30, 14),
        (0x3c, 15),
        (0x40, 16),
        (0x58, 17),
    ] {
        assert_eq!(record.word(offset).unwrap(), row()[lane], "{offset:#x}");
    }
    let bytes = [0x6e, 0x6d, 0x6f, 0x74, 0x75].map(|o| record.byte(o).unwrap());
    assert_eq!(bytes, [2, 3, 4, 5, 6]);
    // Fields the row does not cover keep the init values.
    assert_eq!(record.word(0x1c).unwrap(), 0.75_f32.to_bits());
    assert_eq!(record.byte(0x76).unwrap(), 4);
    assert!(record.word(0x64).is_err());
    assert!(record.byte(0x63).is_err());
    assert!(record.byte(0x78).is_err());
}

#[test]
fn constructed_cache_reports_no_change_for_an_unchanged_record() {
    let mut record = ControlRecord::boot_default(&row());
    let mut cache = UserSnapshotCache::construct(0, &mut record, 1);
    assert_eq!(cache.flag(0x134).unwrap(), 1);
    assert_eq!(cache.flag(0x10f).unwrap(), 1);
    assert_eq!(cache.flag(0x135).unwrap(), 1);
    assert_eq!(cache.class()[0], record.class_word());
    assert!(!cache.refresh_controller(&devices(1)).unwrap());
    assert!(!cache.refresh_flags(&record, 1));
    assert!(!cache.refresh_class(&mut record));
    assert!(!cache.refresh_first_sticks(&record));
    assert!(!cache.refresh_second_sticks(&record));
}

#[test]
fn classic_extension_is_stored_and_selects_the_other_pairs() {
    let mut record = ControlRecord::boot_default(&row());
    let mut cache = UserSnapshotCache::construct(0, &mut record, 0);
    let plain = cache.first_sticks();
    assert!(cache.refresh_controller(&devices(2)).unwrap());
    assert_eq!(cache.classic(), 1);
    assert!(cache.refresh_first_sticks(&record));
    assert_ne!(cache.first_sticks().words[6], plain.words[6]);
    assert_eq!(cache.first_sticks().words[6], record.word(0x1c).unwrap());
    assert!(cache.refresh_second_sticks(&record));
    assert_eq!(cache.second_sticks().words[6], record.word(0x44).unwrap());
}

#[test]
fn gamecube_port_wins_unless_the_channel_is_excluded() {
    let mut record = ControlRecord::boot_default(&row());
    let mut cache = UserSnapshotCache::construct(1, &mut record, 0);
    let mut pad = devices(0);
    pad.gamecube_connected = true;
    assert!(cache.refresh_controller(&pad).is_err());
    pad.gamecube_exclusion = Some((1, 1));
    assert!(!cache.refresh_controller(&pad).unwrap());
    pad.gamecube_exclusion = Some((1, 0));
    assert!(cache.refresh_controller(&pad).unwrap());
    let mut absent = devices(2);
    absent.manager_present = false;
    // No store: the flag keeps its value.
    assert!(!cache.refresh_controller(&absent).unwrap());
    assert_eq!(cache.classic(), 1);
}

#[test]
fn a_changed_record_byte_is_stored_once() {
    let mut record = ControlRecord::boot_default(&row());
    let mut cache = UserSnapshotCache::construct(0, &mut record, 0);
    record.apply_preset(1, &[0; PRESET_WORDS]);
    assert!(cache.refresh_flags(&record, 0));
    assert_eq!(cache.flag(0x139).unwrap(), 0);
    assert!(!cache.refresh_flags(&record, 0));
    assert!(cache.refresh_flags(&record, 1));
}

#[test]
fn class_in_range_reloads_the_record_values() {
    let mut record = ControlRecord::boot_default(&row());
    record.class_word = CLASS_BASE + 4;
    record.class_table[0][4] = 0x1234;
    let cache = UserSnapshotCache::construct(0, &mut record, 0);
    assert_eq!(record.class_values()[0], 0x1234);
    assert_eq!(cache.class()[1], 0x1234);
}

#[test]
fn near_lanes_are_unchanged_and_unordered_lanes_change() {
    let mut cache = StickCache {
        words: [1.0_f32.to_bits(); 9],
        byte: 0,
    };
    let mut near = cache;
    near.words[0] = 1.0005_f32.to_bits();
    assert!(!cache.refresh(near));
    let mut exact = cache;
    exact.words[4] = 1.0005_f32.to_bits();
    assert!(cache.refresh(exact));
    let mut unordered = cache;
    unordered.words[0] = f32::NAN.to_bits();
    assert!(cache.refresh(unordered));
    assert!(cache.refresh(unordered));
}
