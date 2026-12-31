//! Player profiles: the documented part of the original runtime record, its
//! name field, and the host's profile page.
//!
//! [`record`] and [`Name`] describe runtime memory. The Wii save layout, the
//! original profile pages and their character set are not reconstructed.
//! [`menu`] is a host page that stands in for them.
pub mod menu;
pub mod record;

use std::fmt;

/// A runtime name: UTF-16 code units without the terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(Box<[u16]>);

/// Why a string cannot be stored in the runtime name field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// No room for the terminator within [`Name::CAPACITY`].
    TooLong,
    EmbeddedTerminator,
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLong => "the name is longer than 15 characters",
            Self::EmbeddedTerminator => "the name contains a terminator",
        })
    }
}

impl std::error::Error for NameError {}

impl Name {
    /// Code units the unsaved-profile refresh (`8022ffa0`) copies at most,
    /// terminator included.
    pub const CAPACITY: usize = 16;

    /// An empty name is a real value of the original record.
    pub fn new(text: &str) -> Result<Self, NameError> {
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.contains(&0) {
            return Err(NameError::EmbeddedTerminator);
        }
        if units.len() >= Self::CAPACITY {
            return Err(NameError::TooLong);
        }
        Ok(Self(units.into()))
    }

    pub fn units(&self) -> &[u16] {
        &self.0
    }
}

/// Built only from `str`, so the units are always valid UTF-16.
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&String::from_utf16_lossy(&self.0))
    }
}

#[cfg(test)]
mod tests;
