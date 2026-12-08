use serde::{Deserialize, Serialize};

/// The input manager's internal button word. Bits are device-independent:
/// Wii Remote, Classic Controller and GameCube buttons are folded into the
/// same layout. Names describe the physical source; gameplay meaning is
/// assigned elsewhere.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Buttons(pub u32);

impl Buttons {
    pub const NONE: Self = Self(0);
    pub const DPAD_UP: Self = Self(0x0000_0001);
    pub const DPAD_DOWN: Self = Self(0x0000_0002);
    pub const DPAD_LEFT: Self = Self(0x0000_0004);
    pub const DPAD_RIGHT: Self = Self(0x0000_0008);
    pub const STICK1_UP: Self = Self(0x0000_0010);
    pub const STICK1_DOWN: Self = Self(0x0000_0020);
    pub const STICK1_LEFT: Self = Self(0x0000_0040);
    pub const STICK1_RIGHT: Self = Self(0x0000_0080);
    pub const STICK2_UP: Self = Self(0x0000_0100);
    pub const STICK2_DOWN: Self = Self(0x0000_0200);
    pub const STICK2_LEFT: Self = Self(0x0000_0400);
    pub const STICK2_RIGHT: Self = Self(0x0000_0800);
    /// Remote B, Classic b, GameCube B.
    pub const B: Self = Self(0x0000_1000);
    /// Remote A, Classic a, GameCube A.
    pub const A: Self = Self(0x0000_2000);
    /// Remote 1, Classic x, GameCube X.
    pub const ONE_X: Self = Self(0x0000_4000);
    /// Remote 2, Classic y, GameCube Y.
    pub const TWO_Y: Self = Self(0x0000_8000);
    /// Nunchuk C.
    pub const C: Self = Self(0x0001_0000);
    /// Nunchuk Z.
    pub const Z: Self = Self(0x0002_0000);
    /// Remote/Classic Plus, GameCube START.
    pub const PLUS: Self = Self(0x0004_0000);
    pub const MINUS: Self = Self(0x0008_0000);
    /// Classic L, GameCube L (digital or analog past threshold).
    pub const L: Self = Self(0x0010_0000);
    pub const ZL: Self = Self(0x0020_0000);
    /// Classic R, GameCube R (digital or analog past threshold).
    pub const R: Self = Self(0x0040_0000);
    /// Classic ZR, GameCube Z.
    pub const ZR: Self = Self(0x0080_0000);

    /// Bits derived from analog sticks rather than physical buttons.
    pub const STICK_DIRECTIONS: Self = Self(0x0000_0ff0);
    /// High byte kept in the previous word before diffing. Its writer is
    /// unresolved; it is carried, never synthesised.
    pub const RETAINED_HIGH: Self = Self(0xff00_0000);

    pub const fn bits(self) -> u32 {
        self.0
    }
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl std::ops::BitOr for Buttons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}
impl std::ops::BitOrAssign for Buttons {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}
impl std::ops::BitAnd for Buttons {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        self.intersection(rhs)
    }
}
