use serde::{Deserialize, Serialize};

/// Raw KPAD device type byte, preserved for unrecognised values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceType {
    Core,
    Nunchuk,
    Classic,
    /// Any other raw byte. 0xfb and 0xfc are folded to `Core` by the reader;
    /// other values produce no buttons and no pointer update.
    Other(u8),
}

impl DeviceType {
    pub const fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Core,
            1 => Self::Nunchuk,
            2 => Self::Classic,
            other => Self::Other(other),
        }
    }
    pub const fn raw(self) -> u8 {
        match self {
            Self::Core => 0,
            Self::Nunchuk => 1,
            Self::Classic => 2,
            Self::Other(raw) => raw,
        }
    }
}

/// Classic Controller fields of one KPAD sample, in KPAD bit layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ClassicStatus {
    pub hold: u32,
    pub trigger: u32,
    pub release: u32,
    /// Normalised left stick, y positive up.
    pub left_stick: [f32; 2],
    /// Normalised right stick, y positive up.
    pub right_stick: [f32; 2],
}

/// Extension payload of a KPAD sample.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RemoteExtension {
    None,
    /// Normalised Nunchuk stick, y positive up. Nunchuk C/Z arrive in the core
    /// button words (KPAD 0x4000 / 0x2000).
    Nunchuk {
        stick: [f32; 2],
    },
    Classic(ClassicStatus),
}

/// The fields of one KPAD sample that the input manager consumes.
/// Button words use KPAD's core layout (LEFT 0x1 … HOME 0x8000).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RemoteStatus {
    pub hold: u32,
    pub trigger: u32,
    pub release: u32,
    pub device: DeviceType,
    pub extension: RemoteExtension,
    /// Pointer position, each axis in -1..1 (x right, y down).
    pub pointer: [f32; 2],
    /// KPAD `dpd_valid_fg` (non-zero when the pointer is on screen).
    pub pointer_valid: i8,
    /// KPAD `wpad_err`. Values -7..=-1 make the reader reuse the last good
    /// sample and skip the channel update.
    pub error: i8,
}

impl RemoteStatus {
    /// A host-built sample with KPAD-style edges derived from the previous hold
    /// word. The original edges come from KPAD itself; hosts that only have a
    /// held word must derive them the same way KPAD reports single samples.
    pub fn from_hold(hold: u32, previous_hold: u32, device: DeviceType) -> Self {
        let changed = hold ^ previous_hold;
        Self {
            hold,
            trigger: hold & changed,
            release: previous_hold & changed,
            device,
            extension: RemoteExtension::None,
            pointer: [0.0; 2],
            pointer_valid: 0,
            error: 0,
        }
    }
}

/// One GameCube PAD sample (PADStatus fields used by the reader).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCubeStatus {
    pub buttons: u16,
    /// Main stick, raw signed bytes, y positive up.
    pub stick: [i8; 2],
    /// C stick, raw signed bytes, y positive up.
    pub substick: [i8; 2],
    /// Analog L and R, raw 0..255.
    pub triggers: [u8; 2],
}
