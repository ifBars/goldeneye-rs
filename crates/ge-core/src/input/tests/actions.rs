//! Synthetic preset rows; hashes are placed by hand, not copied from data.
use crate::input::*;

const NONE: u32 = 0xffff_ffff;

fn row(bindings: &[(usize, u32)]) -> PresetRow {
    let mut words = [NONE; PRESET_ROW_WORDS];
    for &(offset, hash) in bindings {
        words[offset / 4 - 1] = hash;
    }
    PresetRow {
        key: PRESET_KEY_BASE | 0x70,
        words,
    }
}

fn context(table: BindingTable) -> ActionContext {
    ActionContext {
        table,
        restricted: false,
        gesture_swapped: false,
        tilt: Some([0.0, 0.0]),
    }
}

fn edges(pressed: Buttons, held: Buttons, released: Buttons) -> ChannelEdges {
    ChannelEdges {
        pressed,
        held,
        released,
    }
}

#[test]
fn row_words_are_addressed_by_byte_offset() {
    let r = row(&[(0x04, 1), (0x5c, 2)]);
    assert_eq!(r.word_at(0x04), Some(1));
    assert_eq!(r.word_at(0x5c), Some(2));
    assert_eq!(r.word_at(0x00), None);
    assert_eq!(r.word_at(0x06), None);
    assert_eq!(r.word_at(0x60), None);
}

#[test]
fn button_edges_pass_through_to_the_slot_bit() {
    // Remote A (hash 0x19) in the slot driving bit 0x4.
    let r = row(&[(0x08, 0x7a00_0019)]);
    let out = map_actions(
        &r,
        edges(Buttons::A, Buttons::A, Buttons::NONE),
        context(BindingTable::Remote),
    );
    assert_eq!(out.pressed, ActionBits(0x4));
    assert_eq!(out.held, ActionBits(0x4));
    assert_eq!(out.released, ActionBits::NONE);

    let out = map_actions(
        &r,
        edges(Buttons::NONE, Buttons::NONE, Buttons::A),
        context(BindingTable::Remote),
    );
    assert_eq!(out.released, ActionBits(0x4));
}

#[test]
fn both_slots_for_bit_0x800_contribute() {
    let r = row(&[(0x1c, 0x7a00_001d), (0x24, 0x7a00_001e)]);
    let out = map_actions(
        &r,
        edges(Buttons::PLUS, Buttons::PLUS, Buttons::NONE),
        context(BindingTable::Remote),
    );
    assert_eq!(out.pressed, ActionBits(0x800));
}

#[test]
fn gamecube_modifiers_gate_on_the_held_word() {
    // GC A with Z forbidden in one slot, GC A with Z required in another.
    let r = row(&[(0x04, 0x7a00_0019), (0x08, 0x7a00_0025)]);
    let ctx = context(BindingTable::GameCube);
    let plain = map_actions(&r, edges(Buttons::A, Buttons::A, Buttons::NONE), ctx);
    assert_eq!(plain.pressed, ActionBits(0x10));
    let held = Buttons::A | Buttons::ZR;
    let with_z = map_actions(&r, edges(Buttons::A, held, Buttons::NONE), ctx);
    assert_eq!(with_z.pressed, ActionBits(0x4));
}

#[test]
fn r_modifier_table_maps_stick_two_directions() {
    assert_eq!(
        BindingTable::select(true, false, GAMECUBE_R_MODIFIER_PRESET),
        BindingTable::GameCubeRModifier
    );
    let r = row(&[(0x2c, 0x7a00_0033)]);
    let ctx = context(BindingTable::GameCubeRModifier);
    let down = Buttons::STICK2_DOWN;
    let no_r = map_actions(&r, edges(down, down, Buttons::NONE), ctx);
    assert_eq!(no_r.pressed, ActionBits::NONE);
    let with_r = map_actions(&r, edges(down, down | Buttons::R, Buttons::NONE), ctx);
    assert_eq!(with_r.pressed, ActionBits(0x200));
}

#[test]
fn table_choice_prefers_gamecube_then_dual_analog() {
    assert_eq!(BindingTable::select(true, true, 0), BindingTable::GameCube);
    assert_eq!(BindingTable::select(false, true, 0), BindingTable::Classic);
    assert_eq!(BindingTable::select(false, false, 0), BindingTable::Remote);
}

#[test]
fn gestures_read_the_pressed_high_byte_and_swap_with_handedness() {
    let r = row(&[(0x44, HASH_GESTURE_FIRST), (0x48, HASH_GESTURE_SECOND)]);
    let low = Buttons(0x0200_0000);
    let mut ctx = context(BindingTable::Remote);
    let out = map_actions(&r, edges(low, Buttons::NONE, Buttons::NONE), ctx);
    assert_eq!(out.pressed, ActionBits(0x8000));
    assert_eq!(out.held, ActionBits(0x8000));
    ctx.gesture_swapped = true;
    let out = map_actions(&r, edges(low, Buttons::NONE, Buttons::NONE), ctx);
    assert_eq!(out.pressed, ActionBits(0x10000));
    // A gesture bit only in held does not count.
    let out = map_actions(&r, edges(Buttons::NONE, low, Buttons::NONE), ctx);
    assert_eq!(out.pressed, ActionBits::NONE);
}

#[test]
fn tilt_is_unresolved_without_motion_values() {
    let r = row(&[(0x40, HASH_TILT)]);
    let mut ctx = context(BindingTable::Remote);
    ctx.tilt = None;
    let out = map_actions(&r, ChannelEdges::default(), ctx);
    assert_eq!(out.held, ActionBits::NONE);
    assert_eq!(out.unresolved, ActionBits(0x2000));

    ctx.tilt = Some([0.0, 0.2]);
    let out = map_actions(&r, ChannelEdges::default(), ctx);
    assert_eq!(out.held, ActionBits::NONE, "threshold is strict");
    ctx.tilt = Some([0.0, 0.25]);
    let out = map_actions(&r, ChannelEdges::default(), ctx);
    assert_eq!(out.pressed, ActionBits(0x2000));
    assert_eq!(out.unresolved, ActionBits::NONE);
}

#[test]
fn unmapped_hashes_are_retained_and_contribute_nothing() {
    // Classic has no case for Remote C (0x1b); 0x7d0b0002 is not a button.
    let r = row(&[(0x04, 0x7a00_001b), (0x08, 0x7d0b_0002), (0x0c, 0)]);
    let out = map_actions(
        &r,
        edges(Buttons(u32::MAX), Buttons(u32::MAX), Buttons::NONE),
        context(BindingTable::Classic),
    );
    assert_eq!(out.pressed, ActionBits::NONE);
    assert_eq!(out.unmapped, vec![(0x04, 0x7a00_001b), (0x08, 0x7d0b_0002)]);
}

#[test]
fn restricted_mode_reads_only_its_four_slots() {
    let r = row(&[(0x04, 0x7a00_0019), (0x54, 0x7a00_0019)]);
    let mut ctx = context(BindingTable::Remote);
    ctx.restricted = true;
    let out = map_actions(&r, edges(Buttons::A, Buttons::A, Buttons::NONE), ctx);
    assert_eq!(out.pressed, ActionBits(0x10));
    assert!(out.unmapped.is_empty());
}

#[test]
fn command_merges_and_marks_the_helper_bit_pending() {
    let mapped = MappedActions {
        pressed: ActionBits(0x8000),
        held: ActionBits(0x1),
        released: ActionBits(0x4),
        unresolved: ActionBits::NONE,
        unmapped: Vec::new(),
    };
    let command = command_actions(&mapped);
    assert_eq!(command.pressed, ActionBits(0x8000 | ACTION_MERGED));
    assert_eq!(command.held, ActionBits(0x1));
    assert_eq!(command.unresolved, ActionBits(ACTION_PENDING_HELPER));

    let pending_merge = MappedActions {
        unresolved: ActionBits(0x10000),
        ..MappedActions::default()
    };
    let command = command_actions(&pending_merge);
    assert!(command.unresolved.contains(ACTION_MERGED));
}
