//! Which device drives the single local player, and gamepads in the menus.
//!
//! This is host policy, not reconstructed behaviour. The original assigns a
//! controller to a player before a mission; this host has one local player and
//! follows the last device used. The chosen record still goes through the
//! original channel reader.
use super::{
    bindings::{ClassicButton, RemoteButton},
    channel::HostChannel,
    devices::{ChannelFrame, ChannelInput, Family, PadSnapshot, WiiAttachment, button},
    keyboard::Activity,
};
use ge_core::{
    frontend::Input as MenuInput,
    input::{
        Buttons, ControlDevice, DEFAULT_AXIS_REMAP, RemoteExtension, RemoteFrameContext,
        RemoteStatus,
    },
};
use std::time::Duration;

/// Manager inputs the host supplies to every channel read.
pub const FRAME_CONTEXT: RemoteFrameContext = RemoteFrameContext {
    classic_allowed: true,
    home_suppressed: false,
    auxiliary: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    KeyboardMouse,
    /// The gamepad on this input-manager channel.
    Pad(u8),
}

/// Z and A in the PAD button word.
const GAMECUBE_Z_A: u16 = 0x0110;
const GAMECUBE_A: u16 = 0x0100;

/// One frame of the active device for the local player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerInput {
    pub source: Source,
    /// The gamepad's connection; `None` for the keyboard and mouse.
    pub instance: Option<u32>,
    /// The class the player's preset, layout and turn rates key on.
    pub device: ControlDevice,
    pub sample: ChannelInput,
}

impl PlayerInput {
    pub fn keyboard_mouse(sample: RemoteStatus) -> Self {
        Self {
            source: Source::KeyboardMouse,
            instance: None,
            device: ControlDevice::Remote,
            sample: ChannelInput::Remote(sample),
        }
    }

    /// The original's A, which is the bottom face button of a generic pad and
    /// the E key.
    pub fn confirming(&self) -> bool {
        match &self.sample {
            ChannelInput::Remote(remote) => match remote.extension {
                RemoteExtension::Classic(classic) => {
                    let either = ClassicButton::A.kpad_bit() | ClassicButton::B.kpad_bit();
                    classic.hold & either != 0
                }
                _ => remote.hold & RemoteButton::A.kpad_bit() != 0,
            },
            ChannelInput::GameCube(pad) => pad.buttons & GAMECUBE_Z_A == GAMECUBE_A,
        }
    }

    pub fn confirm_label(&self) -> &'static str {
        match self.source {
            Source::KeyboardMouse => "E",
            Source::Pad(_) => "A",
        }
    }

    /// The scoreboard button is down: the Remote's 2 (the Tab key), a Classic's
    /// Minus (Back on a generic pad) or the GameCube's Z and A, as in the
    /// original's default layouts. It is read here rather than with the
    /// mission's buttons because it also works for a dead player.
    pub fn scoreboard(&self) -> bool {
        match &self.sample {
            ChannelInput::Remote(remote) => match remote.extension {
                RemoteExtension::Classic(classic) => {
                    classic.hold & ClassicButton::Minus.kpad_bit() != 0
                }
                _ => remote.hold & RemoteButton::Two.kpad_bit() != 0,
            },
            ChannelInput::GameCube(pad) => pad.buttons & GAMECUBE_Z_A == GAMECUBE_Z_A,
        }
    }
}

/// Follows the last device used. A gamepad takes over on a fresh button press
/// or a full stick push, so stick drift cannot steal the player; the keyboard
/// and mouse take over on a press or a deliberate cursor move.
pub struct ActiveDevice {
    source: Source,
    presses: PadPresses,
}

impl Default for ActiveDevice {
    fn default() -> Self {
        Self {
            source: Source::KeyboardMouse,
            presses: PadPresses::default(),
        }
    }
}

/// Fresh presses on every gamepad channel. A full stick push counts, and so
/// does a drag on a touch controller.
pub struct PadPresses {
    channels: [HostChannel; 8],
    instances: [Option<u32>; 8],
    /// Each touch controller's last drag total.
    drags: [Option<[f64; 2]>; 8],
}

impl Default for PadPresses {
    fn default() -> Self {
        Self {
            channels: std::array::from_fn(|_| HostChannel::new(DEFAULT_AXIS_REMAP)),
            instances: [None; 8],
            drags: [None; 8],
        }
    }
}

impl PadPresses {
    /// Call once per gamepad pump. True for each channel used since the
    /// previous call.
    pub fn update(&mut self, pads: &ChannelFrame) -> [bool; 8] {
        let mut pressed = [false; 8];
        for (index, channel) in self.channels.iter_mut().enumerate() {
            let sample = pads.samples[index].as_ref();
            if self.instances[index] != pads.instances[index] {
                // A replacement must not inherit the old device's held state.
                *channel = HostChannel::new(DEFAULT_AXIS_REMAP);
                self.instances[index] = pads.instances[index];
                self.drags[index] = None;
            }
            channel.frame_device(sample.is_some(), sample, FRAME_CONTEXT);
            let drag = pads.motion[index];
            let last = std::mem::replace(&mut self.drags[index], drag);
            pressed[index] =
                channel.state().pressed[0] != Buttons::NONE || last.is_some() && last != drag;
        }
        pressed
    }
}

impl ActiveDevice {
    /// Call once per gamepad pump, with the keyboard and mouse activity since
    /// the previous call.
    pub fn update(&mut self, pads: &ChannelFrame, keyboard: Activity) {
        let pressed = self.presses.update(pads).iter().position(|used| *used);
        if let Source::Pad(channel) = self.source {
            // A Remote has no pointer in SDL, so the mouse aims for it and
            // moving the mouse must not take the player away from it.
            let aims_with_mouse = pads.control_device(channel) == Some(ControlDevice::Remote);
            let taken = match keyboard {
                Activity::None => false,
                Activity::Cursor => !aims_with_mouse,
                Activity::Press => true,
            };
            if taken || pads.samples[channel as usize].is_none() {
                self.source = Source::KeyboardMouse;
            }
        }
        if let Some(channel) = pressed {
            self.source = Source::Pad(channel as u8);
        }
    }

    pub fn source(&self) -> Source {
        self.source
    }

    /// The active device's record. A pad that has left falls back to the
    /// keyboard and mouse.
    pub fn player_input(&self, pads: &ChannelFrame, keyboard: RemoteStatus) -> PlayerInput {
        let Source::Pad(channel) = self.source else {
            return PlayerInput::keyboard_mouse(keyboard);
        };
        PlayerInput::pad(pads, channel, Some(keyboard))
            .unwrap_or_else(|| PlayerInput::keyboard_mouse(keyboard))
    }
}

impl PlayerInput {
    /// The gamepad on `channel`, or `None` if it has left. A Remote has no
    /// pointer in SDL, so `mouse` stands in for it when supplied.
    pub fn pad(pads: &ChannelFrame, channel: u8, mouse: Option<RemoteStatus>) -> Option<Self> {
        let mut sample = pads.samples[channel as usize]?;
        let device = pads.control_device(channel)?;
        if let ChannelInput::Remote(remote) = &mut sample
            && device == ControlDevice::Remote
            && remote.pointer_valid == 0
            && let Some(mouse) = mouse
        {
            remote.pointer = mouse.pointer;
            remote.pointer_valid = mouse.pointer_valid;
        }
        Some(Self {
            source: Source::Pad(channel),
            instance: pads.instances[channel as usize],
            device,
            sample,
        })
    }
}

/// What a gamepad asked the host menus to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPress {
    Menu(MenuInput),
    /// Start: continues the title. In a mission it returns to the menu, like
    /// Esc, until the pause menu exists.
    Start,
}

/// Held-direction repeat, as a keyboard would.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(120);
/// Stick travel that counts as a direction, and where it lets go again.
const STICK_PRESS: i16 = 20_000;
const STICK_RELEASE: i16 = 12_000;

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;
const CONFIRM: u8 = 16;
const BACK: u8 = 32;
const START: u8 = 64;
const DIRECTIONS: u8 = UP | DOWN | LEFT | RIGHT;

/// Physical (confirm, back) buttons. Generic pads use the bottom and right
/// face buttons; Nintendo hardware uses its printed A and B.
const fn face_buttons(family: Family) -> (u8, u8) {
    match family {
        Family::ClassicLayout => (button::SOUTH, button::EAST),
        Family::GameCube => (button::SOUTH, button::WEST),
        Family::WiiRemote(
            WiiAttachment::None | WiiAttachment::Nunchuk | WiiAttachment::Classic,
        ) => (button::EAST, button::SOUTH),
    }
}

/// Gamepad navigation for the host menus. Every connected pad navigates.
#[derive(Default)]
pub struct MenuPad {
    /// Per pad, so one pad's held button cannot mask another's press.
    held: [u8; 8],
    stick: [u8; 8],
    repeat: Duration,
}

impl MenuPad {
    /// Call once per gamepad pump. At most one press is reported per pump.
    pub fn frame(&mut self, pads: &ChannelFrame, elapsed: Duration) -> Option<MenuPress> {
        let (mut held, mut pressed) = (0, 0);
        let before = self.held.iter().fold(0, |all, pad| all | pad);
        for (index, stick) in self.stick.iter_mut().enumerate() {
            let (Some(pad), Some(family)) = (&pads.snapshots[index], pads.families[index]) else {
                *stick = 0;
                self.held[index] = 0;
                continue;
            };
            *stick = stick_direction(pad, *stick);
            let now = *stick | buttons(pad, family);
            pressed |= now & !self.held[index];
            self.held[index] = now;
            held |= now;
        }
        let same_direction = held & DIRECTIONS == before & DIRECTIONS;
        if held & DIRECTIONS == 0 || !same_direction {
            self.repeat = REPEAT_DELAY;
        } else {
            self.repeat = self.repeat.saturating_sub(elapsed);
        }
        if pressed & START != 0 {
            return Some(MenuPress::Start);
        }
        if pressed & BACK != 0 {
            return Some(MenuPress::Menu(MenuInput::Back));
        }
        if pressed & CONFIRM != 0 {
            return Some(MenuPress::Menu(MenuInput::Confirm));
        }
        if let Some(input) = direction(pressed) {
            return Some(MenuPress::Menu(input));
        }
        if self.repeat.is_zero() {
            self.repeat = REPEAT_INTERVAL;
            return direction(held).map(MenuPress::Menu);
        }
        None
    }
}

fn direction(bits: u8) -> Option<MenuInput> {
    [
        (UP, MenuInput::Up),
        (DOWN, MenuInput::Down),
        (LEFT, MenuInput::Left),
        (RIGHT, MenuInput::Right),
    ]
    .into_iter()
    .find_map(|(bit, input)| (bits & bit != 0).then_some(input))
}

fn buttons(pad: &PadSnapshot, family: Family) -> u8 {
    let (confirm, back) = face_buttons(family);
    [
        (button::DPAD_UP, UP),
        (button::DPAD_DOWN, DOWN),
        (button::DPAD_LEFT, LEFT),
        (button::DPAD_RIGHT, RIGHT),
        (confirm, CONFIRM),
        (back, BACK),
        (button::START, START),
    ]
    .into_iter()
    .filter(|&(sdl, _)| pad.held(sdl))
    .fold(0, |bits, (_, bit)| bits | bit)
}

/// The left stick's dominant direction, with hysteresis.
fn stick_direction(pad: &PadSnapshot, previous: u8) -> u8 {
    let [x, y] = pad.left.map(i32::from);
    let threshold = |bit: u8| {
        i32::from(if previous == bit {
            STICK_RELEASE
        } else {
            STICK_PRESS
        })
    };
    if y.abs() >= x.abs() {
        if y <= -threshold(UP) {
            return UP;
        }
        if y >= threshold(DOWN) {
            return DOWN;
        }
    } else {
        if x <= -threshold(LEFT) {
            return LEFT;
        }
        if x >= threshold(RIGHT) {
            return RIGHT;
        }
    }
    0
}

#[cfg(test)]
#[path = "tests/player.rs"]
mod tests;
