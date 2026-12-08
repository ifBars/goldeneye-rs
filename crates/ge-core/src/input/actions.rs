//! Per-frame player action words built from one channel's button edges.
//!
//! Action bits are the values the player command carries to the actor. Their
//! gameplay meaning (fire, aim, reload, …) is not yet established, so bits are
//! named by value only. See `docs/player-actions.md`.
use super::{
    Buttons,
    bindings::{Binding, BindingTable, resolve_binding},
    presets::PresetRow,
};
use serde::{Deserialize, Serialize};

/// One player action word.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActionBits(pub u32);

impl ActionBits {
    pub const NONE: Self = Self(0);

    pub const fn contains(self, bit: u32) -> bool {
        self.0 & bit == bit
    }
}

/// Threshold the tilt binding compares both motion values against.
pub const TILT_THRESHOLD: f32 = 0.2;
/// Command post-processing: either of these pressed/held bits adds
/// [`ACTION_MERGED`].
pub const ACTION_MERGE_SOURCES: u32 = 0x0001_8000;
/// Bit added when any [`ACTION_MERGE_SOURCES`] bit is set.
pub const ACTION_MERGED: u32 = 0x0002_0000;
/// Bit added by a helper whose rule is unresolved; always reported pending.
pub const ACTION_PENDING_HELPER: u32 = 0x0004_0000;

/// Normal-mode bindings: preset row word offset and the action bit it drives,
/// in row order. Offset `0x24` is a second binding for bit `0x800`.
pub const NORMAL_SLOTS: [(usize, u32); 18] = [
    (0x04, 0x0010),
    (0x08, 0x0004),
    (0x0c, 0x0040),
    (0x10, 0x0020),
    (0x14, 0x0008),
    (0x18, 0x1000),
    (0x1c, 0x0800),
    (0x20, 0x0080),
    (0x24, 0x0800),
    (0x28, 0x4000),
    (0x2c, 0x0200),
    (0x30, 0x0400),
    (0x34, 0x0100),
    (0x38, 0x0001),
    (0x3c, 0x0002),
    (0x40, 0x2000),
    (0x44, 0x8000),
    (0x48, 0x10000),
];

/// Restricted-mode bindings.
pub const RESTRICTED_SLOTS: [(usize, u32); 4] = [
    (0x38, 0x0001),
    (0x54, 0x0010),
    (0x58, 0x0004),
    (0x5c, 0x0040),
];

/// Channel word 0 edges for one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelEdges {
    pub pressed: Buttons,
    pub held: Buttons,
    pub released: Buttons,
}

/// Inputs the mapper reads besides the preset row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ActionContext {
    pub table: BindingTable,
    /// Restricted-mode predicate; owner not yet identified, caller supplies it.
    pub restricted: bool,
    /// Profile gesture handedness byte is non-zero.
    pub gesture_swapped: bool,
    /// The manager's two motion values for this channel. `None` leaves tilt
    /// bindings unresolved rather than released.
    pub tilt: Option<[f32; 2]>,
}

/// The mapper's three outputs. `unresolved` names bits whose source was not
/// supplied; a bit there may be missing from the other words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappedActions {
    pub pressed: ActionBits,
    pub held: ActionBits,
    pub released: ActionBits,
    pub unresolved: ActionBits,
    /// Bindings whose hash had no case in the selected table, in slot order.
    pub unmapped: Vec<(usize, u32)>,
}

/// Maps one frame of channel edges through a preset row.
pub fn map_actions(row: &PresetRow, edges: ChannelEdges, context: ActionContext) -> MappedActions {
    let slots: &[(usize, u32)] = if context.restricted {
        &RESTRICTED_SLOTS
    } else {
        &NORMAL_SLOTS
    };
    let mut out = MappedActions::default();
    for &(offset, bit) in slots {
        let hash = row.word_at(offset).unwrap_or(0);
        apply_binding(&mut out, offset, hash, bit, edges, context);
    }
    out
}

fn apply_binding(
    out: &mut MappedActions,
    offset: usize,
    hash: u32,
    bit: u32,
    edges: ChannelEdges,
    context: ActionContext,
) {
    match resolve_binding(context.table, hash) {
        Binding::None => {}
        Binding::Gesture(gesture) => {
            // Gesture bits are matched on the pressed word only and drive both
            // pressed and held. The original also sets a player scalar on some
            // matches; that side effect is not modelled here.
            if edges.pressed.0 & gesture.mask(context.gesture_swapped) != 0 {
                out.pressed.0 |= bit;
                out.held.0 |= bit;
            }
        }
        Binding::Tilt => match context.tilt {
            Some([first, second]) => {
                if first > TILT_THRESHOLD || second > TILT_THRESHOLD {
                    out.pressed.0 |= bit;
                    out.held.0 |= bit;
                }
            }
            None => out.unresolved.0 |= bit,
        },
        Binding::Button(binding) => {
            if binding.gates_pass(edges.held) {
                let main = binding.main.0;
                if edges.pressed.0 & main != 0 {
                    out.pressed.0 |= bit;
                }
                if edges.held.0 & main != 0 {
                    out.held.0 |= bit;
                }
                if edges.released.0 & main != 0 {
                    out.released.0 |= bit;
                }
            }
        }
        Binding::Unmapped(raw) => out.unmapped.push((offset, raw)),
    }
}

/// The pressed/held words the player command stores. Released actions are
/// computed by the mapper but not stored in the command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandActions {
    pub pressed: ActionBits,
    pub held: ActionBits,
    /// Bits whose value is not determined by supplied inputs. Always contains
    /// [`ACTION_PENDING_HELPER`].
    pub unresolved: ActionBits,
}

/// Command post-processing: merge, then mark the helper bit pending.
pub fn command_actions(mapped: &MappedActions) -> CommandActions {
    let merge = |word: ActionBits| {
        if word.0 & ACTION_MERGE_SOURCES != 0 {
            ActionBits(word.0 | ACTION_MERGED)
        } else {
            word
        }
    };
    let mut unresolved = mapped.unresolved.0 | ACTION_PENDING_HELPER;
    if mapped.unresolved.0 & ACTION_MERGE_SOURCES != 0 {
        unresolved |= ACTION_MERGED;
    }
    CommandActions {
        pressed: merge(mapped.pressed),
        held: merge(mapped.held),
        unresolved: ActionBits(unresolved),
    }
}
