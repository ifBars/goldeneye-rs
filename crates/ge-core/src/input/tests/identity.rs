//! Action identity and layout cases with synthetic preset rows.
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

fn actions(pressed: u32, held: u32, unresolved: u32) -> CommandActions {
    CommandActions {
        pressed: ActionBits(pressed),
        held: ActionBits(held),
        unresolved: ActionBits(unresolved),
    }
}

#[test]
fn every_action_has_one_identity_in_order() {
    for (identity, action) in ACTION_IDENTITIES.iter().zip(GameplayAction::ALL) {
        assert_eq!(identity.action, action);
        assert_eq!(action_identity(action), *identity);
    }
}

#[test]
fn assigned_bits_are_distinct_mapper_bits() {
    let mut seen = Vec::new();
    for identity in ACTION_IDENTITIES {
        match (identity.bit, identity.evidence) {
            (Some(bit), Evidence::Consumer | Evidence::Candidate) => {
                assert!(
                    NORMAL_SLOTS.iter().any(|&(_, b)| b == bit),
                    "{:?} bit {bit:#x} is not a mapper bit",
                    identity.action
                );
                assert!(!seen.contains(&bit));
                seen.push(bit);
            }
            (None, Evidence::Unresolved) => {}
            other => panic!("{:?}: inconsistent identity {other:?}", identity.action),
        }
    }
}

#[test]
fn melee_and_pause_stay_unassigned() {
    let a = actions(u32::MAX, u32::MAX, 0);
    for action in [GameplayAction::Melee, GameplayAction::Pause] {
        assert_eq!(action_identity(action).read(&a), ActionState::Unassigned);
    }
}

#[test]
fn reading_follows_the_trigger_rule() {
    let switch = action_identity(GameplayAction::NextWeapon);
    let pressed_only = actions(0x200, 0, 0);
    assert_eq!(
        switch.read(&pressed_only),
        ActionState::Known {
            pressed: true,
            held: false,
            active: Some(false),
            evidence: Evidence::Consumer,
        }
    );
    let fire = action_identity(GameplayAction::Fire);
    match fire.read(&actions(0, 0x10, 0)) {
        ActionState::Known { active, .. } => assert_eq!(active, Some(true)),
        other => panic!("{other:?}"),
    }
    let use_action = action_identity(GameplayAction::Use);
    match use_action.read(&actions(0x4, 0x4, 0)) {
        ActionState::Known { active, .. } => assert_eq!(active, None),
        other => panic!("{other:?}"),
    }
    assert_eq!(fire.read(&actions(0, 0, 0x10)), ActionState::Pending);
}

#[test]
fn layouts_select_their_devices_and_defaults() {
    assert_eq!(
        ControlLayout::RemoteNunchuk.default_preset(),
        PRESET_KEY_BASE | 0x02
    );
    assert_eq!(
        ControlLayout::Classic.default_preset(),
        PRESET_KEY_BASE | 0x11
    );
    assert_eq!(
        ControlLayout::GameCube.default_preset(),
        PRESET_KEY_BASE | 0x17
    );
    assert_eq!(
        ControlLayout::GameCube.binding_table(GAMECUBE_R_MODIFIER_PRESET),
        BindingTable::GameCubeRModifier
    );
    assert_eq!(
        ControlLayout::Classic.binding_table(PRESET_KEY_BASE | 0x11),
        BindingTable::Classic
    );
    assert_eq!(
        ControlLayout::RemoteNunchuk.binding_table(PRESET_KEY_BASE | 0x02),
        BindingTable::Remote
    );
}

#[test]
fn physical_buttons_agree_with_the_reader_tables() {
    for b in ControlLayout::RemoteNunchuk.physical_buttons() {
        let internal = core_buttons(b.source);
        assert_eq!(b.internal.unwrap_or(Buttons::NONE), internal, "{}", b.name);
    }
    for b in ControlLayout::Classic.physical_buttons() {
        let internal = classic_buttons(b.source);
        assert_eq!(b.internal.unwrap_or(Buttons::NONE), internal, "{}", b.name);
    }
    for b in ControlLayout::GameCube.physical_buttons() {
        let internal = gamecube_buttons(b.source as u16, [0, 0]);
        assert_eq!(b.internal.unwrap_or(Buttons::NONE), internal, "{}", b.name);
    }
}

#[test]
fn action_bindings_resolve_through_the_layout_table() {
    // Synthetic row: Remote B (code 0x1a) on the fire slot, A (0x19) on use.
    let r = row(&[(0x04, 0x7a00_001a), (0x08, 0x7a00_0019)]);
    let table = ControlLayout::RemoteNunchuk.binding_table(r.key);
    let fire = action_bindings(&r, table, false, GameplayAction::Fire);
    assert_eq!(fire.len(), 1);
    assert_eq!(fire[0].offset, 0x04);
    match fire[0].binding {
        Binding::Button(b) => assert_eq!(b.main, Buttons::B),
        other => panic!("{other:?}"),
    }
    assert!(action_bindings(&r, table, false, GameplayAction::Aim).is_empty());
    assert!(action_bindings(&r, table, false, GameplayAction::Pause).is_empty());
    assert_eq!(slot_bindings(&r, table, false).len(), NORMAL_SLOTS.len());
    assert_eq!(slot_bindings(&r, table, true).len(), RESTRICTED_SLOTS.len());
}
