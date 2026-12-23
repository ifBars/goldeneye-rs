use super::*;
use crate::mission::player::components::Registry;

const FILE: u32 = 0x0102_0017;
const SCRIPT: u32 = 0x0400_0001;

/// Authored lists: four captured controls, then one script at the head of
/// slot 1.
fn owner() -> Animator {
    let player = PlayerId::new(9).unwrap();
    let mut owner =
        Animator::from_constructor(Registry::from_constructor(4).allocate(player).unwrap());
    owner.bind_empty_mode_layers().unwrap();
    let first = owner.controls.allocate(&mut owner.node_ids).unwrap();
    owner
        .controls
        .capture(first, Vec::new(), Vec::new())
        .unwrap();
    owner
        .layers
        .as_mut()
        .unwrap()
        .capture_fresh_slots(&mut owner.controls, &mut owner.node_ids, first, 0x0f)
        .unwrap();
    let script = owner
        .script_children
        .allocate(&mut owner.node_ids, FILE, SCRIPT)
        .unwrap();
    let head = owner.slot_head(1);
    owner.node_ids.link_head(1, script, head).unwrap();
    owner
        .layers
        .as_mut()
        .unwrap()
        .insert_head_fixture(1, script);
    owner
}

#[test]
fn every_slot_is_emptied_and_headers_become_null() {
    let mut owner = owner();
    let count = owner.byte(0x130);
    let weights: Vec<_> = owner
        .layers()
        .unwrap()
        .slots()
        .iter()
        .map(|slot| (slot.weight_bits(), slot.flags_raw()))
        .collect();
    let mut flush = SlotFlush::default();
    assert_eq!(owner.flush_slots(&mut flush).unwrap(), Step::Done(()));
    assert_eq!((flush.controls(), flush.scripts()), (4, 1));
    assert!(flush.returned());
    assert!(owner.controls.is_empty() && owner.script_children.is_empty());
    for (index, slot) in owner.layers().unwrap().slots().iter().enumerate() {
        assert!(slot.nodes_head().is_empty());
        assert_eq!((slot.weight_bits(), slot.flags_raw()), weights[index]);
    }
    for start in [0x138, 0x158, 0x178, 0x198] {
        assert_eq!(
            (owner.word(start), owner.word(start + 4)),
            (Some(0), Some(0))
        );
    }
    assert_eq!(owner.byte(0x130), count);
    // A returned flush never replays.
    assert_eq!(owner.flush_slots(&mut flush).unwrap(), Step::Done(()));
    assert_eq!((flush.controls(), flush.scripts()), (4, 1));
}

#[test]
fn an_animator_without_mode_layers_has_nothing_to_flush() {
    let player = PlayerId::new(9).unwrap();
    let mut owner =
        Animator::from_constructor(Registry::from_constructor(4).allocate(player).unwrap());
    let mut flush = SlotFlush::default();
    assert_eq!(owner.flush_slots(&mut flush).unwrap(), Step::Done(()));
    assert_eq!((flush.controls(), flush.scripts()), (0, 0));
}
