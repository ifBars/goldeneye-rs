//! Gameplay identities for player action bits, and host-agnostic control
//! layouts.
//!
//! Action bits are what the preset mapper writes into the command. The
//! original names none of them; identities here come from what each bit's
//! consumer does in the static image. Each identity carries its evidence
//! grade, and a bit that is only a candidate is never presented as verified.
//! No identity is runtime-verified.
//!
//! [`ControlLayout`] names the three supported controller layouts and the
//! raw device bits of their physical buttons, so a host backend can fill the
//! device records (`RemoteStatus`, `ClassicStatus`, `GameCubeStatus`) that the
//! channel reader consumes. Layouts carry no host or SDL types.
use super::{
    ActionBits, BindingTable, Buttons, CommandActions, ControlDevice, PresetIndices, PresetRow,
    actions::{NORMAL_SLOTS, RESTRICTED_SLOTS},
    bindings::{Binding, resolve_binding},
    presets::select_preset,
};
use serde::{Deserialize, Serialize};

/// Gameplay actions the command must eventually express.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameplayAction {
    Fire,
    Aim,
    Crouch,
    Reload,
    Use,
    NextWeapon,
    PreviousWeapon,
    Melee,
    Pause,
}

impl GameplayAction {
    pub const ALL: [Self; 9] = [
        Self::Fire,
        Self::Aim,
        Self::Crouch,
        Self::Reload,
        Self::Use,
        Self::NextWeapon,
        Self::PreviousWeapon,
        Self::Melee,
        Self::Pause,
    ];
}

/// How an identity is supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Evidence {
    /// The bit's consumer writes or compares the actor state the name
    /// describes.
    Consumer,
    /// Structural hints only; the name is a working label.
    Candidate,
    /// No bit is assigned.
    Unresolved,
}

/// One action's identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionIdentity {
    pub action: GameplayAction,
    /// The command action bit, when one is assigned.
    pub bit: Option<u32>,
    pub evidence: Evidence,
    /// Whether the consumer requires both pressed and held (the actor
    /// dispatcher's rule) or reads the held word alone.
    pub trigger: ActionTrigger,
    /// One-line statement of the evidence.
    pub basis: &'static str,
}

/// Which command words a consumer tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionTrigger {
    /// The bit must be set in both pressed and held.
    PressedAndHeld,
    /// The bit is read from the held word alone.
    Held,
    /// Not established.
    Unknown,
}

const fn identity(
    action: GameplayAction,
    bit: Option<u32>,
    evidence: Evidence,
    trigger: ActionTrigger,
    basis: &'static str,
) -> ActionIdentity {
    ActionIdentity {
        action,
        bit,
        evidence,
        trigger,
        basis,
    }
}

/// Every identity, in [`GameplayAction::ALL`] order.
pub const ACTION_IDENTITIES: [ActionIdentity; 9] = [
    identity(
        GameplayAction::Fire,
        Some(0x0010),
        Evidence::Candidate,
        ActionTrigger::Held,
        "held word drives 8014ce10(actor, 0x10), which also calls the 0x800 routine",
    ),
    identity(
        GameplayAction::Aim,
        Some(0x0040),
        Evidence::Consumer,
        ActionTrigger::Held,
        "held word is compared with actor aim byte +0xd00, which selects the aimed turn set",
    ),
    identity(
        GameplayAction::Crouch,
        Some(0x0020),
        Evidence::Candidate,
        ActionTrigger::PressedAndHeld,
        "8010ff60 toggles stance byte +0xc54, which selects turn gain and camera bob sets",
    ),
    identity(
        GameplayAction::Reload,
        Some(0x0800),
        Evidence::Candidate,
        ActionTrigger::PressedAndHeld,
        "8014dae0 is reached from this bit and from the fire routine; reads weapon def +0x174",
    ),
    identity(
        GameplayAction::Use,
        Some(0x0004),
        Evidence::Candidate,
        ActionTrigger::Unknown,
        "held word is tested by many distinct object routines (8010b1b0, 80112550, ...)",
    ),
    identity(
        GameplayAction::NextWeapon,
        Some(0x0200),
        Evidence::Consumer,
        ActionTrigger::PressedAndHeld,
        "8014f490(actor, +1) writes requested inventory slot +0xc97 from current +0xc96",
    ),
    identity(
        GameplayAction::PreviousWeapon,
        Some(0x4000),
        Evidence::Consumer,
        ActionTrigger::PressedAndHeld,
        "8014f490(actor, -1) writes requested inventory slot +0xc97 from current +0xc96",
    ),
    identity(
        GameplayAction::Melee,
        None,
        Evidence::Unresolved,
        ActionTrigger::Unknown,
        "no consumer found; gesture-bound bit 0x1000 is unexamined",
    ),
    identity(
        GameplayAction::Pause,
        None,
        Evidence::Unresolved,
        ActionTrigger::Unknown,
        "no bit found; default Remote preset binds Plus to 0x8, whose routine writes the slot",
    ),
];

/// The identity for an action.
pub fn action_identity(action: GameplayAction) -> ActionIdentity {
    ACTION_IDENTITIES
        .into_iter()
        .find(|identity| identity.action == action)
        .expect("every action has an identity")
}

/// An action's state in one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionState {
    /// `active` follows the identity's trigger rule.
    Known {
        pressed: bool,
        held: bool,
        active: Option<bool>,
        evidence: Evidence,
    },
    /// The bit is listed as unresolved in this command.
    Pending,
    /// No bit is assigned to the action.
    Unassigned,
}

impl ActionIdentity {
    /// Reads this action from a command's action words.
    pub fn read(&self, actions: &CommandActions) -> ActionState {
        let Some(bit) = self.bit else {
            return ActionState::Unassigned;
        };
        if actions.unresolved.0 & bit != 0 {
            return ActionState::Pending;
        }
        let pressed = actions.pressed.contains(bit);
        let held = actions.held.contains(bit);
        let active = match self.trigger {
            ActionTrigger::PressedAndHeld => Some(pressed && held),
            ActionTrigger::Held => Some(held),
            ActionTrigger::Unknown => None,
        };
        ActionState::Known {
            pressed,
            held,
            active,
            evidence: self.evidence,
        }
    }
}

/// Supported controller layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ControlLayout {
    /// Wii Remote with Nunchuk (KPAD core words, Nunchuk stick).
    RemoteNunchuk,
    /// Classic Controller (KPAD Classic words, two sticks).
    Classic,
    /// GameCube controller (PAD words, two sticks, analog triggers).
    GameCube,
}

/// A physical button and its raw device bit in that layout's device record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysicalButton {
    pub name: &'static str,
    /// Bit in the device record's button word (KPAD core, KPAD Classic or
    /// PAD).
    pub source: u32,
    /// Internal button the reader maps it to; `None` for HOME, which only
    /// requests the HOME menu.
    pub internal: Option<Buttons>,
}

const fn button(name: &'static str, source: u32, internal: Option<Buttons>) -> PhysicalButton {
    PhysicalButton {
        name,
        source,
        internal,
    }
}

const REMOTE_NUNCHUK_BUTTONS: [PhysicalButton; 13] = [
    button("Left", 0x0001, Some(Buttons::DPAD_LEFT)),
    button("Right", 0x0002, Some(Buttons::DPAD_RIGHT)),
    button("Down", 0x0004, Some(Buttons::DPAD_DOWN)),
    button("Up", 0x0008, Some(Buttons::DPAD_UP)),
    button("Plus", 0x0010, Some(Buttons::PLUS)),
    button("2", 0x0100, Some(Buttons::TWO_Y)),
    button("1", 0x0200, Some(Buttons::ONE_X)),
    button("B", 0x0400, Some(Buttons::B)),
    button("A", 0x0800, Some(Buttons::A)),
    button("Minus", 0x1000, Some(Buttons::MINUS)),
    button("Z", 0x2000, Some(Buttons::Z)),
    button("C", 0x4000, Some(Buttons::C)),
    button("Home", 0x8000, None),
];

const CLASSIC_BUTTONS: [PhysicalButton; 15] = [
    button("Up", 0x0001, Some(Buttons::DPAD_UP)),
    button("Left", 0x0002, Some(Buttons::DPAD_LEFT)),
    button("ZR", 0x0004, Some(Buttons::ZR)),
    button("x", 0x0008, Some(Buttons::ONE_X)),
    button("a", 0x0010, Some(Buttons::A)),
    button("y", 0x0020, Some(Buttons::TWO_Y)),
    button("b", 0x0040, Some(Buttons::B)),
    button("ZL", 0x0080, Some(Buttons::ZL)),
    button("R", 0x0200, Some(Buttons::R)),
    button("Plus", 0x0400, Some(Buttons::PLUS)),
    button("Home", 0x0800, None),
    button("Minus", 0x1000, Some(Buttons::MINUS)),
    button("L", 0x2000, Some(Buttons::L)),
    button("Down", 0x4000, Some(Buttons::DPAD_DOWN)),
    button("Right", 0x8000, Some(Buttons::DPAD_RIGHT)),
];

const GAMECUBE_BUTTONS: [PhysicalButton; 12] = [
    button("Left", 0x0001, Some(Buttons::DPAD_LEFT)),
    button("Right", 0x0002, Some(Buttons::DPAD_RIGHT)),
    button("Down", 0x0004, Some(Buttons::DPAD_DOWN)),
    button("Up", 0x0008, Some(Buttons::DPAD_UP)),
    button("Z", 0x0010, Some(Buttons::ZR)),
    button("R", 0x0020, Some(Buttons::R)),
    button("L", 0x0040, Some(Buttons::L)),
    button("A", 0x0100, Some(Buttons::A)),
    button("B", 0x0200, Some(Buttons::B)),
    button("X", 0x0400, Some(Buttons::ONE_X)),
    button("Y", 0x0800, Some(Buttons::TWO_Y)),
    button("Start", 0x1000, Some(Buttons::PLUS)),
];

impl ControlLayout {
    pub const ALL: [Self; 3] = [Self::RemoteNunchuk, Self::Classic, Self::GameCube];

    /// The preset device class.
    pub const fn device(self) -> ControlDevice {
        match self {
            Self::RemoteNunchuk => ControlDevice::Remote,
            Self::Classic => ControlDevice::Classic,
            Self::GameCube => ControlDevice::GameCube,
        }
    }

    /// Whether the player's dual-analog flag is set for this layout.
    pub const fn dual_analog(self) -> bool {
        !matches!(self, Self::RemoteNunchuk)
    }

    /// Whether the player reads a GameCube channel (4..7).
    pub const fn gamecube_channel(self) -> bool {
        matches!(self, Self::GameCube)
    }

    /// The binding table for a preset key.
    pub const fn binding_table(self, preset_key: u32) -> BindingTable {
        BindingTable::select(self.gamecube_channel(), self.dual_analog(), preset_key)
    }

    /// The preset key a new profile selects (normal mode).
    pub fn default_preset(self) -> u32 {
        select_preset(self.device(), PresetIndices::PROFILE_DEFAULT, false).key
    }

    /// Physical buttons in device-bit order. GameCube L and R also set from
    /// analog triggers past the reader's threshold.
    pub const fn physical_buttons(self) -> &'static [PhysicalButton] {
        match self {
            Self::RemoteNunchuk => &REMOTE_NUNCHUK_BUTTONS,
            Self::Classic => &CLASSIC_BUTTONS,
            Self::GameCube => &GAMECUBE_BUTTONS,
        }
    }
}

/// One preset slot as a host would display it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotBinding {
    /// Preset row byte offset.
    pub offset: usize,
    /// Action bit the slot drives.
    pub bit: ActionBits,
    pub binding: Binding,
}

/// Every slot of a row for a layout, in the mapper's slot order.
pub fn slot_bindings(row: &PresetRow, table: BindingTable, restricted: bool) -> Vec<SlotBinding> {
    let slots: &[(usize, u32)] = if restricted {
        &RESTRICTED_SLOTS
    } else {
        &NORMAL_SLOTS
    };
    slots
        .iter()
        .map(|&(offset, bit)| SlotBinding {
            offset,
            bit: ActionBits(bit),
            binding: resolve_binding(table, row.word_at(offset).unwrap_or(0)),
        })
        .collect()
}

/// Bindings that drive an action's bit in a row. Empty for an unassigned
/// action or a row that leaves the bit unbound.
pub fn action_bindings(
    row: &PresetRow,
    table: BindingTable,
    restricted: bool,
    action: GameplayAction,
) -> Vec<SlotBinding> {
    let Some(bit) = action_identity(action).bit else {
        return Vec::new();
    };
    slot_bindings(row, table, restricted)
        .into_iter()
        .filter(|slot| slot.bit.0 == bit && slot.binding != Binding::None)
        .collect()
}
