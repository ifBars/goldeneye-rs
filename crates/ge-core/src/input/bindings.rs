//! Button-hash bindings used by control preset rows.
//!
//! A preset row names each binding with a 32-bit hash. Most hashes resolve,
//! per device table, to an internal button mask plus optional modifier masks
//! that must be held (`required`) or must not be held (`forbidden`). Two
//! gesture hashes and one tilt hash are tested directly by the action mapper
//! before any device table is consulted.
use super::Buttons;
use serde::{Deserialize, Serialize};

/// Gesture binding tested against the pressed word's high byte.
pub const HASH_GESTURE_FIRST: u32 = 0x7a00_0029;
/// Second gesture binding; its mask is the other half of the handedness pair.
pub const HASH_GESTURE_SECOND: u32 = 0x7a00_002a;
/// Tilt binding read from the manager's per-channel motion values.
pub const HASH_TILT: u32 = 0x7a00_0031;
/// GameCube preset whose table uses R as a modifier for stick-2 directions.
pub const GAMECUBE_R_MODIFIER_PRESET: u32 = 0x7c30_001e;

/// Gesture mask for the first gesture when handedness is clear.
pub const GESTURE_MASK_LOW: u32 = 0x0600_0000;
/// Gesture mask for the second gesture when handedness is clear.
pub const GESTURE_MASK_HIGH: u32 = 0x3000_0000;

/// Device-specific hash table chosen by the binding resolver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindingTable {
    /// Wii Remote, with or without Nunchuk.
    Remote,
    /// Classic Controller (the player's dual-analog flag is set on a Wii channel).
    Classic,
    /// GameCube pad with any preset other than the R-modifier preset.
    GameCube,
    /// GameCube pad with preset `0x7c30001e`.
    GameCubeRModifier,
}

impl BindingTable {
    /// Table choice: a GameCube channel (4..) wins, then the dual-analog flag
    /// selects Classic, otherwise Remote. On GameCube the preset key picks the
    /// R-modifier table.
    pub const fn select(gamecube_channel: bool, dual_analog: bool, preset_key: u32) -> Self {
        if gamecube_channel {
            if preset_key == GAMECUBE_R_MODIFIER_PRESET {
                Self::GameCubeRModifier
            } else {
                Self::GameCube
            }
        } else if dual_analog {
            Self::Classic
        } else {
            Self::Remote
        }
    }
}

/// A resolved button binding: `main` maps edges through, subject to the
/// modifier gates evaluated against the held word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonBinding {
    pub main: Buttons,
    /// Every bit must be held; zero means no requirement.
    pub required: Buttons,
    /// No bit may be held; zero means no restriction.
    pub forbidden: Buttons,
}

impl ButtonBinding {
    const fn plain(main: Buttons) -> Self {
        Self {
            main,
            required: Buttons::NONE,
            forbidden: Buttons::NONE,
        }
    }

    const fn requires(main: Buttons, required: Buttons) -> Self {
        Self {
            main,
            required,
            forbidden: Buttons::NONE,
        }
    }

    const fn forbids(main: Buttons, forbidden: Buttons) -> Self {
        Self {
            main,
            required: Buttons::NONE,
            forbidden,
        }
    }

    /// Whether the modifier gates pass for `held`.
    pub fn gates_pass(self, held: Buttons) -> bool {
        let required_ok = self.required.0 == 0 || held.0 & self.required.0 == self.required.0;
        let forbidden_ok = self.forbidden.0 == 0 || held.0 & self.forbidden.0 == 0;
        required_ok && forbidden_ok
    }
}

/// Which gesture a gesture hash names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gesture {
    First,
    Second,
}

impl Gesture {
    /// The pressed-word mask for this gesture. A non-zero handedness byte
    /// swaps the two masks.
    pub const fn mask(self, handedness_swapped: bool) -> u32 {
        match (self, handedness_swapped) {
            (Self::First, false) | (Self::Second, true) => GESTURE_MASK_LOW,
            (Self::First, true) | (Self::Second, false) => GESTURE_MASK_HIGH,
        }
    }
}

/// What a preset word binds to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    /// `0` or `0xffffffff`: the slot is unused.
    None,
    Gesture(Gesture),
    Tilt,
    Button(ButtonBinding),
    /// A hash the selected table has no case for. The resolver zeroes its
    /// outputs first, so such a binding contributes nothing; the raw hash is
    /// retained for diagnostics.
    Unmapped(u32),
}

/// Resolves one preset word for a device table.
pub fn resolve_binding(table: BindingTable, hash: u32) -> Binding {
    match hash {
        0 | 0xffff_ffff => Binding::None,
        HASH_GESTURE_FIRST => Binding::Gesture(Gesture::First),
        HASH_GESTURE_SECOND => Binding::Gesture(Gesture::Second),
        HASH_TILT => Binding::Tilt,
        _ => {
            let resolved = match hash.wrapping_sub(0x7a00_0000) {
                code @ 0..=0xff => table_entry(table, code as u8),
                _ => None,
            };
            resolved.map_or(Binding::Unmapped(hash), Binding::Button)
        }
    }
}

fn dpad(code: u8) -> Option<ButtonBinding> {
    let main = match code {
        0x0b => Buttons::DPAD_LEFT,
        0x0c => Buttons::DPAD_RIGHT,
        0x0d => Buttons::DPAD_UP,
        0x0e => Buttons::DPAD_DOWN,
        _ => return None,
    };
    Some(ButtonBinding::plain(main))
}

fn table_entry(table: BindingTable, code: u8) -> Option<ButtonBinding> {
    if let Some(binding) = dpad(code) {
        return Some(binding);
    }
    use ButtonBinding as B;
    let entry = match table {
        BindingTable::Remote => match code {
            0x01 => B::plain(Buttons::ONE_X),
            0x02 => B::plain(Buttons::TWO_Y),
            0x19 => B::plain(Buttons::A),
            0x1a => B::plain(Buttons::B),
            0x1b => B::plain(Buttons::C),
            0x1c => B::plain(Buttons::Z),
            0x1d => B::plain(Buttons::MINUS),
            0x1e => B::plain(Buttons::PLUS),
            _ => return None,
        },
        BindingTable::Classic => match code {
            0x19 => B::plain(Buttons::A),
            0x1a => B::plain(Buttons::B),
            0x1d => B::plain(Buttons::MINUS),
            0x1e => B::plain(Buttons::PLUS),
            0x23 => B::plain(Buttons::ZL),
            0x24 => B::plain(Buttons::ZR),
            0x2b => B::plain(Buttons::L),
            0x2c => B::plain(Buttons::R),
            0x2d => B::plain(Buttons::ONE_X),
            0x2e => B::plain(Buttons::TWO_Y),
            _ => return None,
        },
        BindingTable::GameCube => {
            // GameCube Z is folded into the internal ZR bit.
            let z = Buttons::ZR;
            match code {
                0x0a => B::plain(Buttons::PLUS),
                0x19 => B::forbids(Buttons::A, z),
                0x1a => B::forbids(Buttons::B, z),
                0x1c => B::plain(z),
                0x25 => B::requires(Buttons::A, z),
                0x26 => B::requires(Buttons::B, z),
                0x27 => B::requires(Buttons::ONE_X, z),
                0x28 => B::requires(Buttons::TWO_Y, z),
                0x2b => B::plain(Buttons::L),
                0x2c => B::plain(Buttons::R),
                0x2d => B::forbids(Buttons::ONE_X, z),
                0x2e => B::forbids(Buttons::TWO_Y, z),
                _ => return None,
            }
        }
        BindingTable::GameCubeRModifier => {
            let r = Buttons::R;
            match code {
                0x0a => B::plain(Buttons::PLUS),
                0x19 => B::forbids(Buttons::A, r),
                0x1a => B::forbids(Buttons::B, r),
                0x1c => B::plain(Buttons::ZR),
                0x2b => B::plain(Buttons::L),
                0x2c => B::plain(r),
                0x2d => B::plain(Buttons::ONE_X),
                0x2e => B::plain(Buttons::TWO_Y),
                0x32 => B::requires(Buttons::STICK2_UP, r),
                0x33 => B::requires(Buttons::STICK2_DOWN, r),
                0x34 => B::requires(Buttons::STICK2_LEFT, r),
                0x35 => B::requires(Buttons::STICK2_RIGHT, r),
                0x36 => B::requires(Buttons::A, r),
                0x37 => B::requires(Buttons::B, r),
                _ => return None,
            }
        }
    };
    Some(entry)
}
