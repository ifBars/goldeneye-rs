//! What a player can rebind, and how one choice changes the bindings.
//!
//! A control is one button of the original's default presets (see
//! `docs/player-command.md`), so rebinding changes which physical key or
//! button presses it. The presets themselves stay as they are.
use super::{
    bindings::{
        Bindings, ClassicButton, GamepadBindings, Input, KeyboardBindings, PadButton, RemoteButton,
    },
    devices::{ChannelFrame, Family},
    gamepad::trigger_byte,
};
use winit::{event::MouseButton, keyboard::KeyCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Fire,
    Aim,
    Reload,
    SwitchWeapon,
    Crouch,
    Use,
    Forward,
    Back,
    Left,
    Right,
}

/// Which kind of device a page rebinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    KeyboardMouse,
    Gamepad,
}

/// A physical key or button a player pressed to bind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Key(Input),
    Pad(PadButton),
}

impl Device {
    /// Gamepads move with the left stick, so only keys have directions.
    pub const fn controls(self) -> &'static [Control] {
        const ALL: &[Control] = &[
            Control::Fire,
            Control::Aim,
            Control::Reload,
            Control::SwitchWeapon,
            Control::Crouch,
            Control::Use,
            Control::Forward,
            Control::Back,
            Control::Left,
            Control::Right,
        ];
        match self {
            Self::KeyboardMouse => ALL,
            Self::Gamepad => ALL.split_at(6).0,
        }
    }
}

impl Control {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fire => "Fire",
            Self::Aim => "Aim",
            Self::Reload => "Reload",
            Self::SwitchWeapon => "Switch Weapon",
            Self::Crouch => "Crouch",
            Self::Use => "Use",
            Self::Forward => "Move Forward",
            Self::Back => "Move Back",
            Self::Left => "Move Left",
            Self::Right => "Move Right",
        }
    }

    /// The Nunchuk or Remote button; `None` for a direction.
    const fn remote(self) -> Option<RemoteButton> {
        Some(match self {
            Self::Fire => RemoteButton::B,
            Self::Aim => RemoteButton::Z,
            Self::Reload => RemoteButton::Minus,
            Self::SwitchWeapon => RemoteButton::One,
            Self::Crouch => RemoteButton::C,
            Self::Use => RemoteButton::A,
            _ => return None,
        })
    }

    const fn classic(self) -> Option<ClassicButton> {
        Some(match self {
            Self::Fire => ClassicButton::Zr,
            Self::Aim => ClassicButton::Zl,
            Self::Reload => ClassicButton::Y,
            Self::SwitchWeapon => ClassicButton::X,
            Self::Crouch => ClassicButton::A,
            Self::Use => ClassicButton::B,
            _ => return None,
        })
    }

    fn direction(self, bindings: &mut KeyboardBindings) -> Option<&mut Vec<Input>> {
        let stick = &mut bindings.nunchuk_stick;
        Some(match self {
            Self::Forward => &mut stick.up,
            Self::Back => &mut stick.down,
            Self::Left => &mut stick.left,
            Self::Right => &mut stick.right,
            _ => return None,
        })
    }

    fn keys(self, bindings: &KeyboardBindings) -> Vec<Input> {
        let stick = &bindings.nunchuk_stick;
        match self {
            Self::Forward => stick.up.clone(),
            Self::Back => stick.down.clone(),
            Self::Left => stick.left.clone(),
            Self::Right => stick.right.clone(),
            _ => pressing(&bindings.buttons, self.remote()),
        }
    }

    fn set_keys(self, bindings: &mut KeyboardBindings, keys: Vec<Input>) {
        if let Some(direction) = self.direction(bindings) {
            *direction = keys;
        } else if let Some(button) = self.remote() {
            replace(&mut bindings.buttons, button, keys);
        }
    }

    fn pads(self, bindings: &GamepadBindings) -> Vec<PadButton> {
        pressing(&bindings.buttons, self.classic())
    }

    /// What presses this control now, for display.
    pub fn bound(self, bindings: &Bindings, device: Device) -> String {
        let names: Vec<String> = match device {
            Device::KeyboardMouse => self.keys(&bindings.keyboard).iter().map(key_name).collect(),
            Device::Gamepad => self
                .pads(&bindings.gamepad)
                .iter()
                .map(|&button| pad_name(button).to_owned())
                .collect(),
        };
        if names.is_empty() {
            "None".to_owned()
        } else {
            names.join(" / ")
        }
    }

    /// Makes `pressed` the only thing that presses this control. If another
    /// control on the page used it, that one takes over what this one had, so
    /// neither ends up without a key. Any other button that used it loses it.
    pub fn bind(self, bindings: &mut Bindings, pressed: Pressed) {
        match pressed {
            Pressed::Key(key) => {
                let keyboard = &mut bindings.keyboard;
                let old = self.keys(keyboard);
                let owner = Device::KeyboardMouse
                    .controls()
                    .iter()
                    .find(|other| **other != self && other.keys(keyboard).contains(&key));
                keyboard.buttons.retain(|(input, _)| *input != key);
                if let Some(owner) = owner {
                    owner.set_keys(keyboard, old);
                }
                self.set_keys(keyboard, vec![key]);
            }
            Pressed::Pad(pad) => {
                let Some(button) = self.classic() else {
                    return;
                };
                let gamepad = &mut bindings.gamepad;
                let old = self.pads(gamepad);
                let owner = Device::Gamepad
                    .controls()
                    .iter()
                    .find(|other| **other != self && other.pads(gamepad).contains(&pad));
                gamepad.buttons.retain(|(input, _)| *input != pad);
                if let Some(owner) = owner.and_then(|owner| owner.classic()) {
                    replace(&mut gamepad.buttons, owner, old);
                }
                replace(&mut gamepad.buttons, button, vec![pad]);
            }
        }
    }
}

fn pressing<I: Copy, B: PartialEq>(buttons: &[(I, B)], wanted: Option<B>) -> Vec<I> {
    buttons
        .iter()
        .filter(|(_, button)| Some(button) == wanted.as_ref())
        .map(|(input, _)| *input)
        .collect()
}

fn replace<I, B: Copy + PartialEq>(buttons: &mut Vec<(I, B)>, button: B, inputs: Vec<I>) {
    buttons.retain(|(_, other)| *other != button);
    buttons.extend(inputs.into_iter().map(|input| (input, button)));
}

fn key_name(input: &Input) -> String {
    match input {
        Input::Mouse(MouseButton::Left) => "Left Click".into(),
        Input::Mouse(MouseButton::Right) => "Right Click".into(),
        Input::Mouse(MouseButton::Middle) => "Middle Click".into(),
        Input::Mouse(MouseButton::Back) => "Mouse Back".into(),
        Input::Mouse(MouseButton::Forward) => "Mouse Forward".into(),
        Input::Mouse(MouseButton::Other(button)) => format!("Mouse {button}"),
        Input::Key(KeyCode::ArrowUp) => "Up Arrow".into(),
        Input::Key(KeyCode::ArrowDown) => "Down Arrow".into(),
        Input::Key(KeyCode::ArrowLeft) => "Left Arrow".into(),
        Input::Key(KeyCode::ArrowRight) => "Right Arrow".into(),
        Input::Key(KeyCode::ShiftLeft) => "Left Shift".into(),
        Input::Key(KeyCode::ShiftRight) => "Right Shift".into(),
        Input::Key(KeyCode::ControlLeft) => "Left Ctrl".into(),
        Input::Key(KeyCode::ControlRight) => "Right Ctrl".into(),
        Input::Key(KeyCode::AltLeft) => "Left Alt".into(),
        Input::Key(KeyCode::AltRight) => "Right Alt".into(),
        Input::Key(KeyCode::CapsLock) => "Caps Lock".into(),
        Input::Key(key) => {
            let name = format!("{key:?}");
            name.trim_start_matches("Key")
                .trim_start_matches("Digit")
                .to_owned()
        }
    }
}

const fn pad_name(button: PadButton) -> &'static str {
    match button {
        PadButton::DpadUp => "D-Pad Up",
        PadButton::DpadDown => "D-Pad Down",
        PadButton::DpadLeft => "D-Pad Left",
        PadButton::DpadRight => "D-Pad Right",
        PadButton::Start => "Start",
        PadButton::Back => "Back",
        PadButton::Guide => "Guide",
        PadButton::LeftThumb => "Left Stick",
        PadButton::RightThumb => "Right Stick",
        PadButton::LeftShoulder => "Left Bumper",
        PadButton::RightShoulder => "Right Bumper",
        PadButton::A => "A",
        PadButton::B => "B",
        PadButton::X => "X",
        PadButton::Y => "Y",
        PadButton::LeftTrigger => "Left Trigger",
        PadButton::RightTrigger => "Right Trigger",
    }
}

/// Buttons that can be bound. Start leaves a mission and Guide belongs to the
/// system, so both stay as they are.
const BINDABLE: [PadButton; 15] = [
    PadButton::DpadUp,
    PadButton::DpadDown,
    PadButton::DpadLeft,
    PadButton::DpadRight,
    PadButton::Back,
    PadButton::LeftThumb,
    PadButton::RightThumb,
    PadButton::LeftShoulder,
    PadButton::RightShoulder,
    PadButton::A,
    PadButton::B,
    PadButton::X,
    PadButton::Y,
    PadButton::LeftTrigger,
    PadButton::RightTrigger,
];

/// Trigger travel that counts as a press while binding, on a 0..255 scale.
const TRIGGER_PRESS: u8 = 128;

/// Finds the next button pressed on a pad that takes bindings. The button that
/// opened the page is still down at first and does not count.
#[derive(Default)]
pub struct PadCapture {
    held: [u32; 8],
    instances: [Option<u32>; 8],
}

impl PadCapture {
    /// Call once per gamepad pump, whether or not a page is waiting.
    pub fn frame(&mut self, pads: &ChannelFrame) -> Option<PadButton> {
        let mut found = None;
        for channel in 0..self.held.len() {
            let snapshot = pads.snapshots[channel]
                .filter(|_| pads.families[channel] == Some(Family::ClassicLayout));
            let held = snapshot.map_or(0, |pad| {
                BINDABLE.iter().enumerate().fold(0, |held, (bit, button)| {
                    let down = match button {
                        PadButton::LeftTrigger => trigger_byte(pad.triggers[0]) >= TRIGGER_PRESS,
                        PadButton::RightTrigger => trigger_byte(pad.triggers[1]) >= TRIGGER_PRESS,
                        _ => button.sdl_button().is_some_and(|index| pad.held(index)),
                    };
                    held | u32::from(down) << bit
                })
            });
            let same = self.instances[channel] == pads.instances[channel];
            let fresh = if same { held & !self.held[channel] } else { 0 };
            if fresh != 0 {
                found = found.or(Some(BINDABLE[fresh.trailing_zeros() as usize]));
            }
            self.held[channel] = held;
            self.instances[channel] = pads.instances[channel];
        }
        found
    }
}

#[cfg(test)]
#[path = "tests/controls.rs"]
mod tests;
