//! The five user-record refresh helpers called by 0x801c79e0, the fields of
//! the `ConfigManager` record they read and the user's cached copy of them.
//!
//! The record is built by `ConfigManager::Init` (0x8022bd20, 0x8022c160, then
//! the preset writer 0x8022fa30). The user constructor's 0x801cc130 seeds the
//! cache from it, so a later refresh stores only what changed. No saved
//! profile is read: the record is the boot default.
use anyhow::{Context, Result, ensure};

/// First of the five value classes that make 0x801cdaa0 reload its value row.
pub const CLASS_BASE: u32 = 0x7d09_001a;
pub const CLASSES: usize = 5;
/// Value words copied per class.
pub const CLASS_ROWS: usize = 8;
/// Preset index `ConfigManager::Init` applies to every user record.
pub const BOOT_PRESET: u32 = 2;
/// Words in one preset table row (0x48 bytes).
pub const PRESET_WORDS: usize = 18;
/// Record word offsets 0x00..=0x60.
const WORDS: usize = 25;
/// Record byte offsets 0x64..=0x77.
const BYTES: usize = 20;
const FIRST_BYTE: u32 = 0x64;
/// `fcmpo` threshold of the two float groups (0x806efeac).
const TOLERANCE: f32 = f32::from_bits(0x3a83_126f);
/// Byte offsets of 0x801cd900's twelve compare-and-store pairs, record to
/// cache, in source order (cache +0x13c..+0x143, then +0x137..+0x13b).
const FLAG_PAIRS: [(u32, u32); 13] = [
    (0x66, 0x13c),
    (0x67, 0x13d),
    (0x68, 0x13e),
    (0x69, 0x13f),
    (0x6a, 0x140),
    (0x6b, 0x141),
    (0x64, 0x142),
    (0x65, 0x143),
    (0x74, 0x137),
    (0x75, 0x138),
    (0x6e, 0x139),
    (0x72, 0x13a),
    (0x6f, 0x13b),
];

/// Fields of one user's record (0x805de6a0 + 0xe8 + user * 0x590) that the
/// helpers read. Other record fields are not modelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRecord {
    words: [u32; WORDS],
    bytes: [u8; BYTES],
    /// +0x148: eight rows of one word per class.
    class_table: [[u32; CLASSES]; CLASS_ROWS],
    /// +0x324.
    class_word: u32,
    /// +0x328..+0x344.
    class_values: [u32; CLASS_ROWS],
}

impl ControlRecord {
    /// The record after `ConfigManager::Init`; `preset` is the user's copy of
    /// preset table row [`BOOT_PRESET`], read from the supplied image.
    pub fn boot_default(preset: &[u32; PRESET_WORDS]) -> Self {
        let mut words = [0; WORDS];
        for (offset, value) in [
            (0x04, 0.4_f32),
            (0x08, 0.5),
            (0x0c, 1.0),
            (0x10, 1.0),
            (0x14, 0.75),
            (0x18, 0.3),
            (0x1c, 0.75),
            (0x20, 0.3),
            (0x24, 0.06),
            (0x28, 0.05),
            (0x2c, 0.675),
            (0x30, 0.7),
            (0x34, 1.0),
            (0x38, 1.0),
            (0x3c, 0.3),
            (0x40, 0.1),
            (0x44, 0.525),
            (0x48, 0.2),
            (0x4c, 0.04),
            (0x50, 0.0),
            (0x54, 0.325),
            (0x58, 0.3),
            (0x5c, 0.25),
            (0x60, 0.75),
        ] {
            words[offset / 4] = value.to_bits();
        }
        let mut bytes = [0; BYTES];
        for (offset, value) in [
            (0x67, 4),
            (0x6d, 1),
            (0x6e, 1),
            (0x71, 1),
            (0x72, 1),
            (0x73, 1),
            (0x74, 1),
            (0x75, 1),
            (0x76, 4),
            (0x77, 4),
        ] {
            bytes[offset - FIRST_BYTE as usize] = value;
        }
        let initial = [
            0x4b00_002f,
            0x4b00_002d,
            0,
            0,
            0,
            0x7d07_0001,
            0x7d07_0001,
            0x7d08_0001,
        ];
        let mut record = Self {
            words,
            bytes,
            class_table: initial.map(|value| [value; CLASSES]),
            class_word: 0x7d09_002e,
            class_values: initial,
        };
        record.apply_preset(BOOT_PRESET, preset);
        record
    }

    /// 0x8022fa30: the preset index and one table row.
    pub fn apply_preset(&mut self, index: u32, row: &[u32; PRESET_WORDS]) {
        self.words[0] = index;
        for (from, to) in [
            (0, 0x60),
            (1, 0x0c),
            (2, 0x10),
            (3, 0x34),
            (4, 0x38),
            (5, 0x5c),
            (8, 0x04),
            (9, 0x08),
            (10, 0x14),
            (11, 0x18),
            (12, 0x54),
            (13, 0x2c),
            (14, 0x30),
            (15, 0x3c),
            (16, 0x40),
            (17, 0x58),
        ] {
            self.words[to / 4] = row[from];
        }
        let [a, b, c, d] = row[6].to_be_bytes();
        let e = row[7].to_be_bytes()[0];
        for (offset, value) in [(0x6e, a), (0x6d, b), (0x6f, c), (0x74, d), (0x75, e)] {
            self.bytes[offset - FIRST_BYTE as usize] = value;
        }
    }

    pub fn word(&self, offset: u32) -> Result<u32> {
        ensure!(offset & 3 == 0, "unaligned control record word");
        self.words
            .get(offset as usize / 4)
            .copied()
            .context("control record word is not modelled")
    }
    pub fn byte(&self, offset: u32) -> Result<u8> {
        offset
            .checked_sub(FIRST_BYTE)
            .and_then(|at| self.bytes.get(at as usize))
            .copied()
            .context("control record byte is not modelled")
    }
    fn flag(&self, offset: u32) -> u8 {
        self.bytes[(offset - FIRST_BYTE) as usize]
    }
    fn at(&self, offset: u32) -> u32 {
        self.words[offset as usize / 4]
    }
    pub fn class_word(&self) -> u32 {
        self.class_word
    }
    pub fn class_values(&self) -> [u32; CLASS_ROWS] {
        self.class_values
    }
}

/// Device state 0x801c82f0 reads for one user's controller channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerDevices {
    /// 0x806ec2d8 is non-NULL.
    pub manager_present: bool,
    /// 0x802b3d50: a GameCube controller is connected on this channel's port.
    pub gamecube_connected: bool,
    /// 0x806ec294 +0x77 and +0x78, read only with a connected GameCube pad.
    pub gamecube_exclusion: Option<(u8, u8)>,
    /// 0x805f71a0 entry of the remote channel; 2 selects the Classic layout.
    pub remote_extension: u32,
}

impl ControllerDevices {
    /// The stored flag, or `None` when the source returns without a store.
    fn classic(&self, index: u32) -> Result<Option<u8>> {
        let mut channel = index;
        if self.manager_present && self.gamecube_connected {
            let (excluded, channel_raw) = self
                .gamecube_exclusion
                .context("GameCube exclusion bytes are unknown")?;
            if excluded == 0 || index != u32::from(channel_raw) {
                channel = index.wrapping_add(4);
            }
        }
        // Signed compare in the source.
        if channel as i32 >= 4 {
            return Ok(Some(1));
        }
        if !self.manager_present {
            return Ok(None);
        }
        let channel = channel & 0xff;
        Ok(Some(u8::from(channel < 4 && self.remote_extension == 2)))
    }
}

/// One float group of the cache: +0x168..+0x18c or +0x190..+0x1b4.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StickCache {
    pub words: [u32; 9],
    pub byte: u8,
}

impl StickCache {
    /// 0x801cdc30 / 0x801cde70: the first four lanes compare within 0.001
    /// (`fcmpo`/`bge`, so unordered counts as changed), the rest exactly.
    fn refresh(&mut self, next: Self) -> bool {
        let lane = |index: usize| {
            (
                f32::from_bits(next.words[index]),
                f32::from_bits(self.words[index]),
            )
        };
        let near = (0..4).all(|index| {
            let (new, old) = lane(index);
            (new - old).abs() < TOLERANCE
        });
        let equal = (4..9).all(|index| {
            let (new, old) = lane(index);
            new == old
        });
        if near && equal && next.byte == self.byte {
            return false;
        }
        *self = next;
        true
    }
}

/// The user fields the helpers write (+0x10f and +0x134..+0x1b4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSnapshotCache {
    /// +0x88: the user's controller channel and record index.
    index: u32,
    byte_10f: u8,
    /// +0x134..+0x143.
    flags: [u8; 16],
    /// +0x144..+0x164.
    class: [u32; 9],
    first: StickCache,
    second: StickCache,
}

impl UserSnapshotCache {
    /// 0x801c7310 and 0x801cc130: +0x10f is 1, the cache is zeroed (+0x135,
    /// +0x139 and +0x13a are 1) and four of the helpers run once.
    pub fn construct(index: u32, record: &mut ControlRecord, widescreen: u8) -> Self {
        let mut flags = [0; 16];
        flags[0] = widescreen;
        for offset in [0x135, 0x139, 0x13a] {
            flags[offset - 0x134] = 1;
        }
        let mut cache = Self {
            index,
            byte_10f: 1,
            flags,
            class: [0; 9],
            first: StickCache::default(),
            second: StickCache::default(),
        };
        cache.refresh_flags(record, widescreen);
        cache.refresh_class(record);
        cache.refresh_first_sticks(record);
        cache.refresh_second_sticks(record);
        cache
    }

    pub fn index(&self) -> u32 {
        self.index
    }
    pub fn flag(&self, offset: u32) -> Result<u8> {
        if offset == 0x10f {
            return Ok(self.byte_10f);
        }
        offset
            .checked_sub(0x134)
            .and_then(|at| self.flags.get(at as usize))
            .copied()
            .context("snapshot byte is outside the cache")
    }
    pub fn classic(&self) -> u8 {
        self.flags[2]
    }
    pub fn class(&self) -> [u32; 9] {
        self.class
    }
    pub fn first_sticks(&self) -> StickCache {
        self.first
    }
    pub fn second_sticks(&self) -> StickCache {
        self.second
    }

    /// 0x801c82f0, after its user player and membership gates.
    pub fn refresh_controller(&mut self, devices: &ControllerDevices) -> Result<bool> {
        let Some(value) = devices.classic(self.index)? else {
            return Ok(false);
        };
        if value == self.flags[2] {
            return Ok(false);
        }
        self.flags[2] = value;
        self.byte_10f = 1;
        Ok(true)
    }

    /// 0x801cd900: the widescreen byte and thirteen record bytes.
    pub fn refresh_flags(&mut self, record: &ControlRecord, widescreen: u8) -> bool {
        let mut changed = false;
        if self.flags[0] != widescreen {
            self.flags[0] = widescreen;
            changed = true;
        }
        for (from, to) in FLAG_PAIRS {
            let value = record.flag(from);
            let slot = &mut self.flags[(to - 0x134) as usize];
            if *slot != value {
                *slot = value;
                changed = true;
            }
        }
        changed
    }

    /// 0x801cdaa0: a class value in range first reloads the record's eight
    /// value words from its table, then the nine words are compared.
    pub fn refresh_class(&mut self, record: &mut ControlRecord) -> bool {
        let class = record.class_word.wrapping_sub(CLASS_BASE) as usize;
        if class < CLASSES {
            record.class_values = record.class_table.map(|row| row[class]);
        }
        let mut next = [record.class_word; 9];
        next[1..].copy_from_slice(&record.class_values);
        let changed = next != self.class;
        self.class = next;
        changed
    }

    fn sticks(&self, record: &ControlRecord, offsets: [u32; 9], byte: u32) -> StickCache {
        StickCache {
            words: offsets.map(|offset| record.at(offset)),
            byte: record.flag(byte),
        }
    }

    /// 0x801cdc30. The pair at +0x14 or +0x1c follows the controller flag.
    pub fn refresh_first_sticks(&mut self, record: &ControlRecord) -> bool {
        let [a, b] = if self.classic() == 0 {
            [0x14, 0x18]
        } else {
            [0x1c, 0x20]
        };
        let next = self.sticks(
            record,
            [0x04, 0x08, 0x0c, 0x10, 0x24, 0x28, a, b, 0x54],
            0x77,
        );
        self.first.refresh(next)
    }

    /// 0x801cde70. The pair at +0x3c or +0x44 follows the controller flag.
    pub fn refresh_second_sticks(&mut self, record: &ControlRecord) -> bool {
        let [a, b] = if self.classic() == 0 {
            [0x3c, 0x40]
        } else {
            [0x44, 0x48]
        };
        let next = self.sticks(
            record,
            [0x2c, 0x30, 0x34, 0x38, 0x4c, 0x50, a, b, 0x58],
            0x76,
        );
        self.second.refresh(next)
    }
}

#[cfg(test)]
mod tests;
