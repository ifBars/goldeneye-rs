//! The other living players, around the player. This is the original's default
//! for split screen, where the radar always shows everyone.
use crate::versus::MAX_PLAYERS;

/// Distance the edge of the disc stands for in split screen, in metres.
/// Inferred from the original radar camera's height and view angle.
const EDGE: f32 = 14.8;
/// Farther marks are pinned this far out, in disc radii.
pub const RIM: f32 = 13.3 / EDGE;
/// Players farther away than this are not marked at all.
const FARTHEST: f32 = 170.;
/// Height difference that counts as another floor.
const FLOOR: f32 = 2.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Level,
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blip {
    /// World offset over the ground, x and z, in disc radii; at most
    /// [`RIM`] long.
    pub offset: [f32; 2],
    /// Farther away than the pinned mark.
    pub on_rim: bool,
    pub elevation: Elevation,
}

/// Marks for offsets in metres from the player.
pub(super) fn blips(offsets: &[Option<[f32; 3]>; MAX_PLAYERS]) -> impl Iterator<Item = Blip> + '_ {
    offsets.iter().flatten().filter_map(|[x, y, z]| {
        let distance = x.hypot(*z);
        if distance > FARTHEST {
            return None;
        }
        let on_rim = distance > RIM * EDGE;
        let reach = if on_rim { distance / RIM } else { EDGE };
        Some(Blip {
            offset: [x / reach, z / reach],
            on_rim,
            elevation: if *y > FLOOR {
                Elevation::Above
            } else if *y < -FLOOR {
                Elevation::Below
            } else {
                Elevation::Level
            },
        })
    })
}
