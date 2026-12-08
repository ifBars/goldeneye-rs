//! Nintendo hardware read through SDL, mapped back to the original records.
//!
//! These devices are the hardware the game reads, so their buttons map one to
//! one and are not rebindable here. Button positions follow SDL 3.4.20's
//! HIDAPI Wii driver and its GameCube adapter mapping:
//!
//! - Wii Remote: A east, B south, 1 west, 2 north, − back, + start,
//!   HOME guide, D-pad as held vertically (KPAD's raw orientation).
//! - Nunchuk: C left shoulder, Z left trigger (digital, full travel when
//!   held), stick on the left axes.
//! - Classic Controller: positional faces (a east, b south, x north,
//!   y west), L/R shoulders, ZL/ZR as digital triggers, HOME guide.
//! - GameCube adapter: A south, B west, X east, Y north, Z right shoulder,
//!   START start, digital L/R on misc3/misc4, analog L/R on the triggers.
//!
//! The IR pointer is not exposed through SDL's gamepad API, so Remote samples
//! carry no pointer (`pointer_valid` 0). It is never synthesised.
use super::devices::{AXIS_MAX, PadSnapshot, WiiAttachment, button};
use ge_core::input::{ClassicStatus, DeviceType, GameCubeStatus, RemoteExtension, RemoteStatus};

/// SDL button → KPAD core bit (Remote, plus Nunchuk C).
const REMOTE_BUTTONS: [(u8, u32); 12] = [
    (button::DPAD_LEFT, 0x0001),
    (button::DPAD_RIGHT, 0x0002),
    (button::DPAD_DOWN, 0x0004),
    (button::DPAD_UP, 0x0008),
    (button::START, 0x0010),
    (button::NORTH, 0x0100),
    (button::WEST, 0x0200),
    (button::SOUTH, 0x0400),
    (button::EAST, 0x0800),
    (button::BACK, 0x1000),
    (button::GUIDE, 0x8000),
    (button::LEFT_SHOULDER, 0x4000),
];
/// KPAD core bit for Nunchuk Z, which SDL reports on the left trigger.
const KPAD_Z: u32 = 0x2000;

/// SDL button → KPAD Classic bit.
const CLASSIC_BUTTONS: [(u8, u32); 13] = [
    (button::DPAD_UP, 0x0001),
    (button::DPAD_LEFT, 0x0002),
    (button::NORTH, 0x0008),
    (button::EAST, 0x0010),
    (button::WEST, 0x0020),
    (button::SOUTH, 0x0040),
    (button::RIGHT_SHOULDER, 0x0200),
    (button::START, 0x0400),
    (button::GUIDE, 0x0800),
    (button::BACK, 0x1000),
    (button::LEFT_SHOULDER, 0x2000),
    (button::DPAD_DOWN, 0x4000),
    (button::DPAD_RIGHT, 0x8000),
];
const CLASSIC_ZL: u32 = 0x0080;
const CLASSIC_ZR: u32 = 0x0004;

/// SDL button → GameCube PAD bit.
const GAMECUBE_BUTTONS: [(u8, u16); 12] = [
    (button::DPAD_LEFT, 0x0001),
    (button::DPAD_RIGHT, 0x0002),
    (button::DPAD_DOWN, 0x0004),
    (button::DPAD_UP, 0x0008),
    (button::RIGHT_SHOULDER, 0x0010),
    (button::MISC4, 0x0020),
    (button::MISC3, 0x0040),
    (button::SOUTH, 0x0100),
    (button::WEST, 0x0200),
    (button::EAST, 0x0400),
    (button::NORTH, 0x0800),
    (button::START, 0x1000),
];

/// SDL's GameCube driver starts each stick's calibration at 128 ± 88 raw
/// counts and each trigger's at 40..216, and rescales that span to its full
/// axis range. Mapping back with the same spans approximates the raw,
/// origin-relative PAD values. SDL widens a span when a stick travels further,
/// so this is not exact; it is unverified against PAD origin data.
pub const GAMECUBE_STICK_SPAN: f32 = 88.0;
pub const GAMECUBE_TRIGGER_SPAN: f32 = 176.0;

/// SDL reports the Wii's digital ZL/ZR/Z as full trigger travel; anything past
/// half counts as held.
const DIGITAL_TRIGGER: i16 = AXIS_MAX / 2;

pub struct Remote {
    attachment: WiiAttachment,
    previous_core: u32,
    previous_classic: u32,
}

impl Remote {
    pub fn new(attachment: WiiAttachment) -> Self {
        Self {
            attachment,
            previous_core: 0,
            previous_classic: 0,
        }
    }

    pub fn sample(&mut self, pad: &PadSnapshot) -> RemoteStatus {
        match self.attachment {
            WiiAttachment::None | WiiAttachment::Nunchuk => {
                let nunchuk = self.attachment == WiiAttachment::Nunchuk;
                let mut hold = bits(pad, &REMOTE_BUTTONS);
                if !nunchuk {
                    // No Nunchuk: SDL's shoulder/trigger slots carry nothing.
                    hold &= !0x4000;
                } else if pad.triggers[0] > DIGITAL_TRIGGER {
                    hold |= KPAD_Z;
                }
                let mut status = RemoteStatus::from_hold(
                    hold,
                    self.previous_core,
                    if nunchuk {
                        DeviceType::Nunchuk
                    } else {
                        DeviceType::Core
                    },
                );
                if nunchuk {
                    status.extension = RemoteExtension::Nunchuk {
                        stick: normalised(pad.left),
                    };
                }
                self.previous_core = hold;
                status
            }
            WiiAttachment::Classic => {
                let mut hold = bits(pad, &CLASSIC_BUTTONS);
                if pad.triggers[0] > DIGITAL_TRIGGER {
                    hold |= CLASSIC_ZL;
                }
                if pad.triggers[1] > DIGITAL_TRIGGER {
                    hold |= CLASSIC_ZR;
                }
                let changed = hold ^ self.previous_classic;
                let classic = ClassicStatus {
                    hold,
                    trigger: hold & changed,
                    release: self.previous_classic & changed,
                    left_stick: normalised(pad.left),
                    right_stick: normalised(pad.right),
                };
                self.previous_classic = hold;
                let mut status = RemoteStatus::from_hold(0, 0, DeviceType::Classic);
                status.extension = RemoteExtension::Classic(classic);
                status
            }
        }
    }
}

/// A GameCube adapter port's PAD record.
pub fn gamecube(pad: &PadSnapshot) -> GameCubeStatus {
    let buttons = GAMECUBE_BUTTONS
        .iter()
        .filter(|(index, _)| pad.held(*index))
        .fold(0, |acc, (_, bit)| acc | bit);
    GameCubeStatus {
        buttons,
        stick: raw_stick(pad.left),
        substick: raw_stick(pad.right),
        triggers: pad.triggers.map(|t| {
            (f32::from(t.max(0)) / f32::from(AXIS_MAX) * GAMECUBE_TRIGGER_SPAN).round() as u8
        }),
    }
}

fn bits(pad: &PadSnapshot, table: &[(u8, u32)]) -> u32 {
    table
        .iter()
        .filter(|(index, _)| pad.held(*index))
        .fold(0, |acc, (_, bit)| acc | bit)
}

/// SDL stick (y down) to a KPAD-style normalised stick (y up), no dead zone.
fn normalised([x, y]: [i16; 2]) -> [f32; 2] {
    let full = f32::from(AXIS_MAX);
    [
        (f32::from(x) / full).clamp(-1.0, 1.0),
        (-f32::from(y) / full).clamp(-1.0, 1.0),
    ]
}

/// SDL stick (y down) to raw signed PAD counts (y up).
fn raw_stick([x, y]: [i16; 2]) -> [i8; 2] {
    let scale = |v: f32| {
        (v / f32::from(AXIS_MAX) * GAMECUBE_STICK_SPAN)
            .round()
            .clamp(-GAMECUBE_STICK_SPAN, GAMECUBE_STICK_SPAN) as i8
    };
    [scale(f32::from(x)), scale(-f32::from(y))]
}

#[cfg(test)]
#[path = "tests/wii.rs"]
mod tests;
