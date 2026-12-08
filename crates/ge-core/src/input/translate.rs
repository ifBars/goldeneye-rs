//! Source-bit to internal-bit tables. Every row was derived from the reader's
//! remap instructions one source bit at a time.
use super::Buttons;

const CORE_MAP: [(u32, Buttons); 12] = [
    (0x0001, Buttons::DPAD_LEFT),
    (0x0002, Buttons::DPAD_RIGHT),
    (0x0004, Buttons::DPAD_DOWN),
    (0x0008, Buttons::DPAD_UP),
    (0x0010, Buttons::PLUS),
    (0x0100, Buttons::TWO_Y),
    (0x0200, Buttons::ONE_X),
    (0x0400, Buttons::B),
    (0x0800, Buttons::A),
    (0x1000, Buttons::MINUS),
    (0x2000, Buttons::Z),
    (0x4000, Buttons::C),
];

const CLASSIC_MAP: [(u32, Buttons); 14] = [
    (0x0001, Buttons::DPAD_UP),
    (0x0002, Buttons::DPAD_LEFT),
    (0x0004, Buttons::ZR),
    (0x0008, Buttons::ONE_X),
    (0x0010, Buttons::A),
    (0x0020, Buttons::TWO_Y),
    (0x0040, Buttons::B),
    (0x0080, Buttons::ZL),
    (0x0200, Buttons::R),
    (0x0400, Buttons::PLUS),
    (0x1000, Buttons::MINUS),
    (0x2000, Buttons::L),
    (0x4000, Buttons::DPAD_DOWN),
    (0x8000, Buttons::DPAD_RIGHT),
];

const GAMECUBE_MAP: [(u16, Buttons); 10] = [
    (0x0001, Buttons::DPAD_LEFT),
    (0x0002, Buttons::DPAD_RIGHT),
    (0x0004, Buttons::DPAD_DOWN),
    (0x0008, Buttons::DPAD_UP),
    (0x0010, Buttons::ZR),
    (0x0100, Buttons::A),
    (0x0200, Buttons::B),
    (0x0400, Buttons::ONE_X),
    (0x0800, Buttons::TWO_Y),
    (0x1000, Buttons::PLUS),
];
const GAMECUBE_L: u16 = 0x0040;
const GAMECUBE_R: u16 = 0x0020;

/// Analog GameCube triggers are clamped to this value before use.
pub const GAMECUBE_TRIGGER_CLAMP: u8 = 110;
/// A clamped analog trigger strictly above this value also sets L/R.
pub const GAMECUBE_TRIGGER_DIGITAL: u8 = 16;
pub const GAMECUBE_STICK_DIVISOR: f32 = 56.0;
pub const GAMECUBE_SUBSTICK_DIVISOR: f32 = 44.0;

/// KPAD core (Remote and Nunchuk C/Z) word to internal bits. HOME is unmapped.
pub fn core_buttons(kpad: u32) -> Buttons {
    map(kpad, &CORE_MAP)
}

/// KPAD Classic word to internal bits. HOME is unmapped.
pub fn classic_buttons(kpad: u32) -> Buttons {
    map(kpad, &CLASSIC_MAP)
}

/// GameCube buttons plus analog trigger thresholds to internal bits.
pub fn gamecube_buttons(buttons: u16, triggers: [u8; 2]) -> Buttons {
    let mut out = Buttons::NONE;
    for &(bit, internal) in &GAMECUBE_MAP {
        if buttons & bit != 0 {
            out |= internal;
        }
    }
    let [l, r] = triggers.map(|t| t.min(GAMECUBE_TRIGGER_CLAMP));
    if buttons & GAMECUBE_L != 0 || l > GAMECUBE_TRIGGER_DIGITAL {
        out |= Buttons::L;
    }
    if buttons & GAMECUBE_R != 0 || r > GAMECUBE_TRIGGER_DIGITAL {
        out |= Buttons::R;
    }
    out
}

fn map(word: u32, table: &[(u32, Buttons)]) -> Buttons {
    table
        .iter()
        .filter(|(bit, _)| word & bit != 0)
        .fold(Buttons::NONE, |acc, &(_, internal)| acc | internal)
}

/// Direction bits from normalised Wii axes stored as (x, -y). Strict ±0.75.
pub(super) fn wii_stick_bits(axes: [f32; 4]) -> Buttons {
    const T: f32 = 0.75;
    let dirs = [
        (axes[0] < -T, Buttons::STICK1_LEFT),
        (axes[0] > T, Buttons::STICK1_RIGHT),
        (axes[1] < -T, Buttons::STICK1_UP),
        (axes[1] > T, Buttons::STICK1_DOWN),
        (axes[2] < -T, Buttons::STICK2_LEFT),
        (axes[2] > T, Buttons::STICK2_RIGHT),
        (axes[3] < -T, Buttons::STICK2_UP),
        (axes[3] > T, Buttons::STICK2_DOWN),
    ];
    collect(&dirs)
}

/// Direction bits from raw GameCube sticks (y positive up). Strict ±32.
pub(super) fn gamecube_stick_bits(stick: [i8; 2], substick: [i8; 2]) -> Buttons {
    const T: i8 = 32;
    let dirs = [
        (stick[0] < -T, Buttons::STICK1_LEFT),
        (stick[0] > T, Buttons::STICK1_RIGHT),
        (stick[1] > T, Buttons::STICK1_UP),
        (stick[1] < -T, Buttons::STICK1_DOWN),
        (substick[0] < -T, Buttons::STICK2_LEFT),
        (substick[0] > T, Buttons::STICK2_RIGHT),
        (substick[1] > T, Buttons::STICK2_UP),
        (substick[1] < -T, Buttons::STICK2_DOWN),
    ];
    collect(&dirs)
}

fn collect(dirs: &[(bool, Buttons)]) -> Buttons {
    dirs.iter()
        .filter(|(on, _)| *on)
        .fold(Buttons::NONE, |acc, &(_, b)| acc | b)
}
