//! Versioned Windows input bindings, stored beside the frontend settings.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::PathBuf};
use winit::{event::MouseButton, keyboard::KeyCode};

const MAX_BYTES: u64 = 16 * 1024;
const SCHEMA_VERSION: u32 = 1;

/// Wii Remote and Nunchuk buttons, as KPAD core bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RemoteButton {
    Left,
    Right,
    Down,
    Up,
    Plus,
    Two,
    One,
    B,
    A,
    Minus,
    Z,
    C,
    Home,
}

impl RemoteButton {
    pub const fn kpad_bit(self) -> u32 {
        match self {
            Self::Left => 0x0001,
            Self::Right => 0x0002,
            Self::Down => 0x0004,
            Self::Up => 0x0008,
            Self::Plus => 0x0010,
            Self::Two => 0x0100,
            Self::One => 0x0200,
            Self::B => 0x0400,
            Self::A => 0x0800,
            Self::Minus => 0x1000,
            Self::Z => 0x2000,
            Self::C => 0x4000,
            Self::Home => 0x8000,
        }
    }
}

/// Classic Controller buttons, as KPAD Classic bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClassicButton {
    Up,
    Left,
    Zr,
    X,
    A,
    Y,
    B,
    Zl,
    R,
    Plus,
    Home,
    Minus,
    L,
    Down,
    Right,
}

impl ClassicButton {
    pub const fn kpad_bit(self) -> u32 {
        match self {
            Self::Up => 0x0001,
            Self::Left => 0x0002,
            Self::Zr => 0x0004,
            Self::X => 0x0008,
            Self::A => 0x0010,
            Self::Y => 0x0020,
            Self::B => 0x0040,
            Self::Zl => 0x0080,
            Self::R => 0x0200,
            Self::Plus => 0x0400,
            Self::Home => 0x0800,
            Self::Minus => 0x1000,
            Self::L => 0x2000,
            Self::Down => 0x4000,
            Self::Right => 0x8000,
        }
    }
}

/// A keyboard key or mouse button, stored by stable name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Input {
    Key(KeyCode),
    Mouse(MouseButton),
}

const KEYS: &[KeyCode] = &[
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Space,
    KeyCode::Tab,
    KeyCode::Escape,
    KeyCode::Enter,
    KeyCode::Backspace,
    KeyCode::ShiftLeft,
    KeyCode::ShiftRight,
    KeyCode::ControlLeft,
    KeyCode::ControlRight,
    KeyCode::AltLeft,
    KeyCode::AltRight,
    KeyCode::CapsLock,
];

impl From<Input> for String {
    fn from(input: Input) -> Self {
        match input {
            Input::Key(key) => format!("{key:?}"),
            Input::Mouse(MouseButton::Left) => "MouseLeft".into(),
            Input::Mouse(MouseButton::Right) => "MouseRight".into(),
            Input::Mouse(MouseButton::Middle) => "MouseMiddle".into(),
            Input::Mouse(MouseButton::Back) => "MouseBack".into(),
            Input::Mouse(MouseButton::Forward) => "MouseForward".into(),
            Input::Mouse(MouseButton::Other(n)) => format!("MouseOther{n}"),
        }
    }
}

impl TryFrom<String> for Input {
    type Error = String;
    fn try_from(name: String) -> Result<Self, String> {
        let mouse = match name.as_str() {
            "MouseLeft" => Some(MouseButton::Left),
            "MouseRight" => Some(MouseButton::Right),
            "MouseMiddle" => Some(MouseButton::Middle),
            "MouseBack" => Some(MouseButton::Back),
            "MouseForward" => Some(MouseButton::Forward),
            _ => name
                .strip_prefix("MouseOther")
                .and_then(|n| n.parse().ok())
                .map(MouseButton::Other),
        };
        if let Some(button) = mouse {
            return Ok(Self::Mouse(button));
        }
        KEYS.iter()
            .find(|key| format!("{key:?}") == name)
            .map(|&key| Self::Key(key))
            .ok_or_else(|| format!("unsupported input name {name:?}"))
    }
}

/// Keys that deflect the Nunchuk stick fully in one direction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickKeys {
    pub up: Vec<Input>,
    pub down: Vec<Input>,
    pub left: Vec<Input>,
    pub right: Vec<Input>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyboardBindings {
    pub buttons: Vec<(Input, RemoteButton)>,
    pub nunchuk_stick: StickKeys,
}

/// Generic gamepad buttons by position, named after the Xbox labels in that
/// position (`A` is the bottom face button, SDL's south). Stored names are
/// stable across the XInput-era and SDL backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadButton {
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Start,
    Back,
    Guide,
    LeftThumb,
    RightThumb,
    LeftShoulder,
    RightShoulder,
    A,
    B,
    X,
    Y,
    LeftTrigger,
    RightTrigger,
}

impl PadButton {
    /// SDL gamepad button index; triggers are analog and have none.
    pub const fn sdl_button(self) -> Option<u8> {
        use super::devices::button;
        Some(match self {
            Self::DpadUp => button::DPAD_UP,
            Self::DpadDown => button::DPAD_DOWN,
            Self::DpadLeft => button::DPAD_LEFT,
            Self::DpadRight => button::DPAD_RIGHT,
            Self::Start => button::START,
            Self::Back => button::BACK,
            Self::Guide => button::GUIDE,
            Self::LeftThumb => button::LEFT_STICK,
            Self::RightThumb => button::RIGHT_STICK,
            Self::LeftShoulder => button::LEFT_SHOULDER,
            Self::RightShoulder => button::RIGHT_SHOULDER,
            Self::A => button::SOUTH,
            Self::B => button::EAST,
            Self::X => button::WEST,
            Self::Y => button::NORTH,
            Self::LeftTrigger | Self::RightTrigger => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GamepadBindings {
    pub buttons: Vec<(PadButton, ClassicButton)>,
    /// Trigger travel on a 0..255 scale (SDL's 0..32767 rescaled) at which a
    /// trigger counts as pressed.
    pub trigger_threshold: u8,
    /// Radial thumbstick dead zones on SDL's -32768..32767 scale. They apply
    /// only to generic pads; Wii Remote and GameCube sticks keep their
    /// original-path handling.
    pub left_dead_zone: u16,
    pub right_dead_zone: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bindings {
    pub keyboard: KeyboardBindings,
    pub gamepad: GamepadBindings,
}

impl Default for Bindings {
    /// Port defaults. These are physical-device choices for Windows, not
    /// the game's control presets, which remain unresolved.
    fn default() -> Self {
        use Input::{Key, Mouse};
        Self {
            keyboard: KeyboardBindings {
                buttons: vec![
                    (Mouse(MouseButton::Left), RemoteButton::B),
                    (Mouse(MouseButton::Right), RemoteButton::Z),
                    (Key(KeyCode::KeyE), RemoteButton::A),
                    (Key(KeyCode::Space), RemoteButton::C),
                    (Key(KeyCode::ControlLeft), RemoteButton::C),
                    (Key(KeyCode::Digit1), RemoteButton::One),
                    (Key(KeyCode::Digit2), RemoteButton::Two),
                    (Key(KeyCode::Tab), RemoteButton::Two),
                    (Key(KeyCode::KeyQ), RemoteButton::Minus),
                    (Key(KeyCode::KeyR), RemoteButton::Minus),
                    (Key(KeyCode::Escape), RemoteButton::Plus),
                    (Key(KeyCode::KeyH), RemoteButton::Home),
                    (Key(KeyCode::ArrowUp), RemoteButton::Up),
                    (Key(KeyCode::ArrowDown), RemoteButton::Down),
                    (Key(KeyCode::ArrowLeft), RemoteButton::Left),
                    (Key(KeyCode::ArrowRight), RemoteButton::Right),
                ],
                nunchuk_stick: StickKeys {
                    up: vec![Key(KeyCode::KeyW)],
                    down: vec![Key(KeyCode::KeyS)],
                    left: vec![Key(KeyCode::KeyA)],
                    right: vec![Key(KeyCode::KeyD)],
                },
            },
            gamepad: GamepadBindings {
                // Positional face mapping: the Classic's bottom button is b.
                buttons: vec![
                    (PadButton::A, ClassicButton::B),
                    (PadButton::B, ClassicButton::A),
                    (PadButton::X, ClassicButton::Y),
                    (PadButton::Y, ClassicButton::X),
                    (PadButton::LeftShoulder, ClassicButton::L),
                    (PadButton::RightShoulder, ClassicButton::R),
                    (PadButton::LeftTrigger, ClassicButton::Zl),
                    (PadButton::RightTrigger, ClassicButton::Zr),
                    (PadButton::Start, ClassicButton::Plus),
                    (PadButton::Back, ClassicButton::Minus),
                    (PadButton::DpadUp, ClassicButton::Up),
                    (PadButton::DpadDown, ClassicButton::Down),
                    (PadButton::DpadLeft, ClassicButton::Left),
                    (PadButton::DpadRight, ClassicButton::Right),
                ],
                // XInput's documented XINPUT_GAMEPAD_* threshold constants,
                // kept as port defaults on SDL's matching axis scale.
                trigger_threshold: 30,
                left_dead_zone: 7849,
                right_dead_zone: 8689,
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u32,
    bindings: Bindings,
}

/// Default location: `%LOCALAPPDATA%\GoldenEyeRewrite\gameplay-input.json`.
pub fn default_path() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is unavailable")?)
            .join("GoldenEyeRewrite")
            .join("gameplay-input.json"),
    )
}

/// Missing file → defaults. A malformed or oversized file is an error and is
/// never silently replaced.
pub fn load(path: &std::path::Path) -> Result<Bindings> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Bindings::default());
        }
        Err(error) => {
            return Err(error).with_context(|| format!("reading bindings {}", path.display()));
        }
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_BYTES,
        "bindings file exceeds {MAX_BYTES} bytes: {}",
        path.display()
    );
    let document: Document = serde_json::from_slice(&bytes).with_context(|| {
        format!(
            "invalid bindings file {}; preserve or move it before restarting",
            path.display()
        )
    })?;
    if document.schema_version != SCHEMA_VERSION {
        bail!("unsupported bindings schema in {}", path.display());
    }
    Ok(document.bindings)
}

pub fn save(path: &std::path::Path, bindings: &Bindings) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(&Document {
        schema_version: SCHEMA_VERSION,
        bindings: bindings.clone(),
    })?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "bindings exceed budget");
    crate::menu::preferences::write_atomic(path, &bytes)
        .with_context(|| format!("saving bindings {}", path.display()))
}

#[cfg(test)]
#[path = "tests/bindings.rs"]
mod tests;
