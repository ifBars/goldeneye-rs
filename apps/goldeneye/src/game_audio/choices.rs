//! Which source sound a cue plays. A cue is listed only once its sound has been
//! identified in the supported edition; the rest use stand-ins.
use ge_core::sound::Cue;

const LAND: u32 = 0x2d70_76fd;
const HARD_LAND: u32 = 0x2d70_85a9;

/// Decoded when a level loads, so their first use is not silent.
pub(super) const PRELOAD: &[u32] = &[LAND, HARD_LAND];

pub(super) fn source_sound(cue: Cue) -> Option<u32> {
    match cue {
        Cue::Land { hard: false } => Some(LAND),
        Cue::Land { hard: true } => Some(HARD_LAND),
        Cue::Resource { sound } => Some(sound),
        _ => None,
    }
}
