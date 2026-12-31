//! Known fields of the original per-player profile record in runtime memory.
//!
//! The shared owner holds four records after a prefix. Only the fields that a
//! reconstructed reader or the new-profile initializer (`8022c160`) reaches
//! are named; every other byte of the record is unknown. These are runtime
//! offsets, not save-file offsets, and which fields the Wii save keeps is
//! unknown.

/// Bytes of the shared owner before the first record.
pub const OWNER_PREFIX: u32 = 0xe8;
/// Distance between records.
pub const STRIDE: u32 = 0x590;
/// Local-user ordinals that own a record. This is not the number of save
/// slots, which is unknown.
pub const RECORDS: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Twenty-four floats, `input::ProfileControlFloats`.
    ControlFloats,
    /// `input::AutoCentre` enable byte.
    AutoCentre,
    /// Pointer aim option; a new profile stores 1.
    AimOption,
    /// Byte of the aimed turn settings.
    AimedByte,
    /// Byte of the unaimed turn settings.
    UnaimedByte,
    /// Name the session setup caller reads.
    Name,
    /// Second name field. A new profile clears it; its capacity is unknown.
    AlternateName,
}

impl Field {
    pub const ALL: [Self; 7] = [
        Self::ControlFloats,
        Self::AutoCentre,
        Self::AimOption,
        Self::AimedByte,
        Self::UnaimedByte,
        Self::Name,
        Self::AlternateName,
    ];

    /// Offset within one record.
    pub const fn offset(self) -> u32 {
        match self {
            Self::ControlFloats => 0x04,
            Self::AutoCentre => 0x6d,
            Self::AimOption => 0x74,
            Self::AimedByte => 0x76,
            Self::UnaimedByte => 0x77,
            Self::Name => 0x7c,
            Self::AlternateName => 0x298,
        }
    }

    /// Offset within the shared owner, or `None` for a local user that owns
    /// no record.
    pub const fn owner_offset(self, ordinal: u32) -> Option<u32> {
        if ordinal >= RECORDS {
            return None;
        }
        Some(OWNER_PREFIX + ordinal * STRIDE + self.offset())
    }
}
