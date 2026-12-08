//! Name argument assembled by the caller before constructing a local user.
//! The factory retains the supplied name; it does not select a profile.
use anyhow::{Result, ensure};

/// The two reached local-user call sites use different names and record fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    SessionSetup,
    AlternateSetup,
}

impl Caller {
    /// Offset within the caller's shared profile-state owner, not a disc or
    /// save-file offset. Only the first four local-user ordinals read it.
    pub const fn profile_name_offset(self, ordinal: u32) -> Option<u32> {
        if ordinal >= 4 {
            return None;
        }
        let field = match self {
            Self::SessionSetup => 0x7c,
            Self::AlternateSetup => 0x298,
        };
        Some(0xe8 + ordinal * 0x590 + field)
    }
}

/// Host resolution of the caller's requested name field. An empty captured
/// name is a real override, not evidence that the field or profile is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileName<'a> {
    Unavailable,
    Captured(&'a [u16]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection<'a> {
    PendingProfileName,
    CallerDefault(&'a [u16]),
    ProfileOverride(&'a [u16]),
}

/// Inputs are already-reached string contents without their terminator. The
/// caller provides its actual default separately. This does not read storage
/// or treat missing save data as an initialized record.
pub fn select<'a>(
    caller: Caller,
    ordinal: u32,
    caller_default: &'a [u16],
    profile: ProfileName<'a>,
) -> Result<Selection<'a>> {
    if caller.profile_name_offset(ordinal).is_none() {
        validate(caller_default)?;
        return Ok(Selection::CallerDefault(caller_default));
    }
    match profile {
        ProfileName::Unavailable => Ok(Selection::PendingProfileName),
        ProfileName::Captured(name) => {
            validate(name)?;
            Ok(Selection::ProfileOverride(name))
        }
    }
}

fn validate(units: &[u16]) -> Result<()> {
    ensure!(
        units.len() <= usize::from(u16::MAX) && !units.contains(&0),
        "invalid local-user name snapshot"
    );
    Ok(())
}

#[cfg(test)]
mod tests;
