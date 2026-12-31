//! The other living players, around the player.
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

/// With dots only for firing players, how long one stays after a shot, and the
/// part of that in which it fades.
const SHOT_SECONDS: f32 = 3.;
const SHOT_FADE_SECONDS: f32 = 1.;

/// An enemy to mark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// From the player, in metres.
    pub offset: [f32; 3],
    pub opacity: f32,
}

/// Where a player last fired, while the radar still shows it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LastShot(Option<([f32; 3], f32)>);

impl LastShot {
    /// `fired_at` is the player's place if they fired this frame.
    pub fn step(&mut self, fired_at: Option<[f32; 3]>, seconds: f32) {
        self.0 = match fired_at {
            Some(place) => Some((place, SHOT_SECONDS)),
            None => self
                .0
                .map(|(place, left)| (place, left - seconds))
                .filter(|(_, left)| *left > 0.),
        };
    }

    /// The place and the opacity of its mark.
    pub fn mark(&self) -> Option<([f32; 3], f32)> {
        self.0
            .map(|(place, left)| (place, (left / SHOT_FADE_SECONDS).min(1.)))
    }
}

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
    pub opacity: f32,
}

pub(super) fn blips(contacts: &[Option<Contact>; MAX_PLAYERS]) -> impl Iterator<Item = Blip> + '_ {
    contacts.iter().flatten().filter_map(|contact| {
        let [x, y, z] = contact.offset;
        let distance = x.hypot(z);
        if distance > FARTHEST {
            return None;
        }
        let on_rim = distance > RIM * EDGE;
        let reach = if on_rim { distance / RIM } else { EDGE };
        Some(Blip {
            offset: [x / reach, z / reach],
            on_rim,
            elevation: if y > FLOOR {
                Elevation::Above
            } else if y < -FLOOR {
                Elevation::Below
            } else {
                Elevation::Level
            },
            opacity: contact.opacity,
        })
    })
}
