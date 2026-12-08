//! Control preset rows and the per-player preset selection rule.
use serde::{Deserialize, Serialize};

/// Preset keys are `PRESET_KEY_BASE | n`.
pub const PRESET_KEY_BASE: u32 = 0x7c30_0000;
/// Bytes in one preset row: a key word followed by 23 binding words.
pub const PRESET_ROW_BYTES: usize = 0x60;
/// Binding words after the key.
pub const PRESET_ROW_WORDS: usize = 23;

/// One preset row with every binding word kept raw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetRow {
    pub key: u32,
    /// Words at row offsets `0x04..=0x5c`, in source order.
    pub words: [u32; PRESET_ROW_WORDS],
}

impl PresetRow {
    /// The word at a row byte offset (`0x04..=0x5c`, 4-aligned).
    pub fn word_at(&self, offset: usize) -> Option<u32> {
        if offset < 4 || !offset.is_multiple_of(4) {
            return None;
        }
        self.words.get(offset / 4 - 1).copied()
    }

    /// Restricted-mode look layout: the word at `+0x4c` names layout 1 when it
    /// is `0x7d0b0002` or `0x7d0b0003`, otherwise layout 0.
    pub fn restricted_layout(&self) -> u8 {
        let word = self.word_at(0x4c).unwrap_or(0);
        u8::from(word.wrapping_sub(0x7d0b_0002) <= 1)
    }
}

/// Sorted preset rows as the loader keeps them; lookup is by exact key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetTable {
    rows: Vec<PresetRow>,
}

impl PresetTable {
    /// Builds the table in key order. Equal keys keep their source order.
    pub fn from_rows(rows: impl IntoIterator<Item = PresetRow>) -> Self {
        let mut rows: Vec<PresetRow> = rows.into_iter().collect();
        rows.sort_by_key(|row| row.key);
        Self { rows }
    }

    pub fn rows(&self) -> &[PresetRow] {
        &self.rows
    }

    /// A row by key. With duplicate keys the binary search may return any of
    /// them; the original lookup has the same property.
    pub fn find(&self, key: u32) -> Option<&PresetRow> {
        self.rows
            .binary_search_by_key(&key, |row| row.key)
            .ok()
            .map(|index| &self.rows[index])
    }
}

/// The device class preset selection keys on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlDevice {
    Remote,
    Classic,
    GameCube,
}

impl ControlDevice {
    /// A GameCube channel wins, then the player's dual-analog flag means
    /// Classic, otherwise Remote.
    pub const fn select(gamecube_channel: bool, dual_analog: bool) -> Self {
        if gamecube_channel {
            Self::GameCube
        } else if dual_analog {
            Self::Classic
        } else {
            Self::Remote
        }
    }
}

/// Per-player preset index bytes copied from the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetIndices {
    pub remote: u8,
    pub classic: u8,
    pub gamecube: u8,
    pub restricted_remote: u8,
    pub restricted_classic: u8,
    pub restricted_gamecube: u8,
}

impl PresetIndices {
    /// New-profile values (Classic index 4, every other index 0).
    pub const PROFILE_DEFAULT: Self = Self {
        remote: 0,
        classic: 4,
        gamecube: 0,
        restricted_remote: 0,
        restricted_classic: 0,
        restricted_gamecube: 0,
    };
}

/// Selected preset key plus the two raw flag bytes the selector writes.
/// Their consumers are unresolved; they are reported, not interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetSelection {
    pub key: u32,
    pub flag_a: bool,
    pub flag_b: bool,
}

const fn pick(n: u32, flag_a: bool, flag_b: bool) -> PresetSelection {
    PresetSelection {
        key: PRESET_KEY_BASE | n,
        flag_a,
        flag_b,
    }
}

/// Remote preset per index 0..=12 (flag B in the second field).
const REMOTE_PRESETS: [(u32, bool); 13] = [
    (0x02, false),
    (0x1f, true),
    (0x20, false),
    (0x22, true),
    (0x21, false),
    (0x25, true),
    (0x08, false),
    (0x23, false),
    (0x24, false),
    (0x09, false),
    (0x0a, true),
    (0x04, false),
    (0x05, true),
];

/// The preset selector. `restricted` is the result of a mode predicate whose
/// owner is not yet identified; the caller must supply it.
pub fn select_preset(
    device: ControlDevice,
    indices: PresetIndices,
    restricted: bool,
) -> PresetSelection {
    if restricted {
        return select_restricted(device, indices);
    }
    match device {
        ControlDevice::GameCube => match indices.gamecube {
            1 => pick(0x18, false, true),
            2 => pick(0x19, false, false),
            3 => pick(0x1a, false, true),
            4 => pick(0x1e, false, false),
            _ => pick(0x17, false, false),
        },
        ControlDevice::Classic => match indices.classic {
            1 => pick(0x26, false, false),
            2 => pick(0x0d, false, true),
            3 => pick(0x27, false, true),
            4 => pick(0x11, true, false),
            5 => pick(0x28, true, false),
            6 => pick(0x13, true, true),
            7 => pick(0x29, true, true),
            _ => pick(0x0b, false, false),
        },
        ControlDevice::Remote => {
            let (n, flag_b) = REMOTE_PRESETS
                .get(indices.remote as usize)
                .copied()
                .unwrap_or(REMOTE_PRESETS[0]);
            pick(n, false, flag_b)
        }
    }
}

fn select_restricted(device: ControlDevice, indices: PresetIndices) -> PresetSelection {
    match device {
        ControlDevice::GameCube => match indices.restricted_gamecube {
            1 => pick(0x37, false, false),
            2 => pick(0x38, false, true),
            3 => pick(0x39, false, true),
            4 => pick(0x3a, false, false),
            _ => pick(0x36, false, false),
        },
        ControlDevice::Classic => {
            let second_group = indices.classic >= 4;
            let base = if second_group { 0x32 } else { 0x2e };
            match indices.restricted_classic {
                1 => pick(base + 1, second_group, false),
                2 => pick(base + 2, second_group, true),
                3 => pick(base + 3, second_group, true),
                _ => pick(base, second_group, false),
            }
        }
        ControlDevice::Remote => match indices.restricted_remote {
            n @ 1..=3 => pick(0x2a + n as u32, false, false),
            _ => pick(0x2a, false, false),
        },
    }
}
