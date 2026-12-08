use crate::input::*;

fn indices() -> PresetIndices {
    PresetIndices::PROFILE_DEFAULT
}

#[test]
fn profile_defaults_select_the_recorded_keys() {
    let pick = |device| select_preset(device, indices(), false);
    assert_eq!(pick(ControlDevice::Remote).key, 0x7c30_0002);
    let classic = pick(ControlDevice::Classic);
    assert_eq!(classic.key, 0x7c30_0011);
    assert!(classic.flag_a && !classic.flag_b);
    assert_eq!(pick(ControlDevice::GameCube).key, 0x7c30_0017);
}

#[test]
fn remote_indices_follow_the_table_and_fall_back_to_zero() {
    let keys: Vec<(u32, bool)> = (0..=13)
        .map(|n| {
            let s = select_preset(
                ControlDevice::Remote,
                PresetIndices {
                    remote: n,
                    ..indices()
                },
                false,
            );
            (s.key & 0xff, s.flag_b)
        })
        .collect();
    assert_eq!(
        keys,
        vec![
            (0x02, false),
            (0x1f, true),
            (0x20, false),
            (0x22, true),
            (0x21, false),
            (0x25, true),
            (0x08, false),
            (0x23, false),
            (0x24, false),
            (0x09, false),
            (0x0a, true),
            (0x04, false),
            (0x05, true),
            (0x02, false),
        ]
    );
}

#[test]
fn restricted_classic_group_follows_the_normal_classic_index() {
    let low = PresetIndices {
        classic: 3,
        restricted_classic: 2,
        ..indices()
    };
    let s = select_preset(ControlDevice::Classic, low, true);
    assert_eq!((s.key, s.flag_a, s.flag_b), (0x7c30_0030, false, true));
    let high = PresetIndices {
        classic: 4,
        restricted_classic: 9,
        ..indices()
    };
    let s = select_preset(ControlDevice::Classic, high, true);
    assert_eq!((s.key, s.flag_a, s.flag_b), (0x7c30_0032, true, false));
}

#[test]
fn restricted_remote_and_gamecube_ranges() {
    let r = |n| {
        select_preset(
            ControlDevice::Remote,
            PresetIndices {
                restricted_remote: n,
                ..indices()
            },
            true,
        )
        .key
    };
    assert_eq!(
        [r(0), r(1), r(3), r(4)],
        [0x7c30_002a, 0x7c30_002b, 0x7c30_002d, 0x7c30_002a]
    );
    let g = select_preset(
        ControlDevice::GameCube,
        PresetIndices {
            restricted_gamecube: 4,
            ..indices()
        },
        true,
    );
    assert_eq!(g.key, 0x7c30_003a);
}

#[test]
fn device_choice_prefers_gamecube_channel() {
    assert_eq!(ControlDevice::select(true, true), ControlDevice::GameCube);
    assert_eq!(ControlDevice::select(false, true), ControlDevice::Classic);
    assert_eq!(ControlDevice::select(false, false), ControlDevice::Remote);
}

#[test]
fn table_sorts_rows_and_finds_by_key() {
    let row = |key| PresetRow {
        key,
        words: [0; PRESET_ROW_WORDS],
    };
    let table = PresetTable::from_rows([row(0x7c30_0009), row(0x7c30_0002), row(0x7c30_0005)]);
    let keys: Vec<u32> = table.rows().iter().map(|r| r.key).collect();
    assert_eq!(keys, vec![0x7c30_0002, 0x7c30_0005, 0x7c30_0009]);
    assert!(table.find(0x7c30_0005).is_some());
    assert!(table.find(0x7c30_0006).is_none());
}

#[test]
fn restricted_layout_reads_word_0x4c() {
    let mut row = PresetRow {
        key: 0,
        words: [0; PRESET_ROW_WORDS],
    };
    for (word, layout) in [
        (0x7d0b_0001, 0),
        (0x7d0b_0002, 1),
        (0x7d0b_0003, 1),
        (0x7d0b_0004, 0),
        (0, 0),
    ] {
        row.words[0x4c / 4 - 1] = word;
        assert_eq!(row.restricted_layout(), layout, "{word:#x}");
    }
}
