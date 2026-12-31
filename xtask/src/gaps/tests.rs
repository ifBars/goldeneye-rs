use super::*;
use ge_assets::mission::trigger_scripts::{Instruction, PROGRAM_VERSION, Program};

fn row(ops: &[u8]) -> RowUsage {
    RowUsage {
        native_type_index: 0,
        script: Script::Program(Program {
            address: 0,
            directory_word_raw: 0,
            word0_raw: 0,
            event_states: [0xff; 32],
            tag_raw: [0; 6],
            byte2c_raw: 0,
            variable_count: 0,
            global_count: 0,
            version: PROGRAM_VERSION,
            tail_raw: [0; 3],
            states: Vec::new(),
            instructions: ops
                .iter()
                .map(|&op| Instruction {
                    op,
                    b1: 0,
                    b2: 0,
                    b3: 0,
                    w4: 0,
                    w8: 0,
                })
                .collect(),
        }),
    }
}

fn plain(script: Script) -> RowUsage {
    RowUsage {
        native_type_index: 0,
        script,
    }
}

/// Two opcodes the interpreter lacks, taken from the build so that adding a
/// rule for any one opcode does not break these tests.
fn missing() -> [u8; 2] {
    let mut ops = (0..=u8::MAX).filter(|op| !decoded(*op));
    [ops.next().unwrap(), ops.next().unwrap()]
}

#[test]
fn a_level_counts_rows_and_keeps_only_what_is_missing() {
    let [first, second] = missing();
    let mut level = Level::default();
    level.add(&row(&[0x17]), None);
    level.add(
        &row(&[first, first, second, 0x17]),
        Some(Kind::Subtype(0xa5)),
    );
    level.add(&plain(Script::Absent), Some(Kind::Subtype(0xa5)));
    level.add(&plain(Script::Unreadable), Some(Kind::Native(200)));
    assert_eq!((level.rows, level.scripts, level.unreadable), (4, 2, 1));
    assert_eq!(level.blocked, [BTreeSet::from([first, second])]);
    assert_eq!(
        level.kinds,
        BTreeMap::from([(Kind::Subtype(0xa5), 2), (Kind::Native(200), 1)])
    );
}

#[test]
fn gaps_come_in_play_order_then_by_reach() {
    let [first, second] = missing();
    let mut levels = vec![Level::default(), Level::default()];
    levels[0].add(&row(&[second]), Some(Kind::Subtype(2)));
    levels[0].add(&plain(Script::Absent), Some(Kind::Subtype(3)));
    levels[1].add(&row(&[first]), Some(Kind::Subtype(1)));
    levels[1].add(&row(&[first, second]), Some(Kind::Subtype(3)));
    let ops = opcode_gaps(&levels);
    let summary: Vec<_> = ops
        .iter()
        .map(|gap| (gap.key, gap.uses, gap.alone, gap.levels, gap.first))
        .collect();
    assert_eq!(summary, [(second, 2, 1, 2, 0), (first, 2, 1, 1, 1)]);
    let kinds: Vec<_> = kind_gaps(&levels).iter().map(|gap| gap.key).collect();
    assert_eq!(
        kinds,
        [Kind::Subtype(3), Kind::Subtype(2), Kind::Subtype(1)]
    );
}

#[test]
fn the_report_names_what_each_level_needs_first() {
    let [first, _] = missing();
    let mut levels = vec![Level::default(), Level::default()];
    levels[0].name = "one".into();
    levels[1].name = "two".into();
    levels[0].add(&row(&[0x17]), None);
    levels[1].add(&row(&[first]), Some(Kind::Native(200)));
    let text = render(&levels);
    let line = |name: &str| {
        text.lines()
            .find(|line| line.trim_start().starts_with(name))
            .unwrap()
            .to_owned()
    };
    assert!(line("one ").trim_end().ends_with('0'));
    assert!(line("two ").ends_with(&format!("kind native 200, opcode {first:02x}")));
}

#[test]
fn resource_names_lose_their_folder_and_extension() {
    assert_eq!(stem("x:\\bin\\mt_one.edb"), "mt_one");
    assert_eq!(stem("plain"), "plain");
}
