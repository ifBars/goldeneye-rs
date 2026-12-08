//! Player look-stick selection from the four channel axes.
use serde::{Deserialize, Serialize};

/// Stick layout selected from the per-player layout byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LookLayout {
    /// Look on stick 2 (raw byte 0 and any value other than 1..=3).
    SecondStick,
    /// Look on stick 1.
    FirstStick,
    /// Look x from stick 1, look y from stick 2.
    FirstXSecondY,
    /// Look x from stick 2, look y from stick 1.
    SecondXFirstY,
}

impl LookLayout {
    pub const fn from_raw(raw: u8) -> Self {
        match raw {
            1 => Self::FirstStick,
            2 => Self::FirstXSecondY,
            3 => Self::SecondXFirstY,
            _ => Self::SecondStick,
        }
    }
}

/// Both sticks with y positive up, as the player reader builds them from
/// `GetAxis` (x, -y storage negated back).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct StickPair {
    pub first: [f32; 2],
    pub second: [f32; 2],
}

impl StickPair {
    /// Builds the pair from stored axes `[s1x, -s1y, s2x, -s2y]`.
    pub fn from_axes(axes: [f32; 4]) -> Self {
        Self {
            first: [axes[0], -axes[1]],
            second: [axes[2], -axes[3]],
        }
    }
}

/// The look vector for a layout. Gating (player flags that zero stick 2) is
/// the caller's responsibility and is not inferred here.
pub fn select_look(layout: LookLayout, sticks: StickPair) -> [f32; 2] {
    let StickPair { first, second } = sticks;
    match layout {
        LookLayout::SecondStick => second,
        LookLayout::FirstStick => first,
        LookLayout::FirstXSecondY => [first[0], second[1]],
        LookLayout::SecondXFirstY => [second[0], first[1]],
    }
}
