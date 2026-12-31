//! Messages between the page and the game.
//!
//! A phone sends one text message to join, then only fixed-size binary
//! controller states. Anything else ends the connection.
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Bit positions follow the W3C standard gamepad button order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Button {
    South = 0,
    East = 1,
    West = 2,
    North = 3,
    LeftShoulder = 4,
    RightShoulder = 5,
    LeftTrigger = 6,
    RightTrigger = 7,
    Back = 8,
    Start = 9,
    LeftStick = 10,
    RightStick = 11,
    DpadUp = 12,
    DpadDown = 13,
    DpadLeft = 14,
    DpadRight = 15,
}

/// One phone's controls.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadState {
    /// Bit `n` is the [`Button`] with value `n`.
    pub buttons: u16,
    /// Move stick, x right and y down, over the whole `i16` range.
    pub stick: [i16; 2],
    /// Total look drag in radians, x right and y up. It only ever accumulates,
    /// so a reader that skips frames loses nothing.
    pub motion: [f64; 2],
}

impl PadState {
    pub const fn held(&self, button: Button) -> bool {
        self.buttons & (1 << button as u8) != 0
    }
}

/// One decoded state message. `look` is relative to the previous message.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StateMessage {
    pub buttons: u16,
    pub stick: [i16; 2],
    pub look: [f32; 2],
}

const STATE: u8 = 1;
const STATE_BYTES: usize = 15;
/// The largest message a phone may send.
pub(crate) const MAX_MESSAGE: usize = 256;

impl StateMessage {
    /// Little-endian: tag, buttons `u16`, stick `i16` x and y, look `f32` x and
    /// y in radians.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; STATE_BYTES] = bytes.try_into().ok()?;
        if bytes[0] != STATE {
            return None;
        }
        let short = |at: usize| [bytes[at], bytes[at + 1]];
        let float = |at: usize| {
            f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let look = [float(7), float(11)];
        // No single touch event turns more than half way round.
        if !look.iter().all(|angle| angle.abs() <= PI) {
            return None;
        }
        Some(Self {
            buttons: u16::from_le_bytes(short(1)),
            stick: [i16::from_le_bytes(short(3)), i16::from_le_bytes(short(5))],
            look,
        })
    }
}

/// Every binary message a joined phone may send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PhoneMessage {
    State(StateMessage),
    /// The oldest picture still on its way has been shown.
    Shown,
    /// The screen size to draw this player's view for, or zeros for none.
    View([u16; 2]),
}

impl PhoneMessage {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        match *bytes {
            [2] => Some(Self::Shown),
            [3, a, b, c, d] => Some(Self::View([
                u16::from_le_bytes([a, b]),
                u16::from_le_bytes([c, d]),
            ])),
            _ => StateMessage::decode(bytes).map(Self::State),
        }
    }
}

/// The first message: a token from an earlier join, the code on the game's
/// screen, or both.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Join {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
}

/// Which controls the page shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Screen {
    #[default]
    Menu,
    Mission,
    /// A finished match: the player's view without the mission's buttons.
    Ended,
    /// The same, with one button that sends [`Button::South`].
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Refusal {
    /// The code is wrong, or a remembered token is no longer known.
    Code,
    /// Too many wrong codes from this address.
    Wait,
    /// Every place is taken.
    Full,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum ServerMessage<'a> {
    Joined { token: &'a str },
    Refused { reason: Refusal },
    Screen { screen: Screen },
}

impl ServerMessage<'_> {
    pub fn text(&self) -> String {
        serde_json::to_string(self).expect("plain message fields serialize")
    }
}

#[cfg(test)]
#[path = "tests/protocol.rs"]
mod tests;
