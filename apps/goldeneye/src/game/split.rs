//! Split-screen layout, a native stand-in: the original's two-player view
//! rectangles are not reconstructed.
use super::presentation::{AimPoint, CameraSnapshot};
use ge_core::versus::SplitLayout;

pub(crate) const MAX_PLAYERS: usize = crate::gameplay_input::local_players::MAX_LOCAL_PLAYERS;
/// Pixels left unpainted between the two views.
const GAP: u32 = 2;

/// Where a player's feet are and which way the body faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlayerPose {
    pub position: [f32; 3],
    /// Radians; zero faces +Z.
    pub yaw: f32,
}

/// What one player's part of the screen shows.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct PlayerView {
    /// The view the latest camera update committed, with the split-screen
    /// field of view already applied.
    pub camera: Option<CameraSnapshot>,
    /// Where the player aims in that view.
    pub aim: Option<AimPoint>,
    /// Where others see the player; `None` while dead.
    pub pose: Option<PlayerPose>,
    /// 0 standing, 1 fully crouched.
    pub crouch: f32,
    /// The player left the ground in a fall.
    pub falling: bool,
    pub grip: crate::character::Grip,
    /// Where this player's recent shots landed.
    pub impacts: super::live_weapon::Impacts,
    pub status: super::status::PlayerStatus,
    /// Grenades and blasts, the same for every player.
    pub grenades: super::live_grenades::AllDrawn,
    /// Guns on the ground, the same for every player.
    pub guns: [Option<[f32; 3]>; super::pickups::MAX_SHOWN],
    /// Target boards that wait for a shot.
    pub boards: [Option<ge_core::combat::Board>; ge_render::figure::MAX_BOARDS],
}

/// Each player's part of the window in pixels: x, y, width, height. Two
/// players get equal halves, the first one's at the top or on the left.
pub(crate) fn views(size: [u32; 2], players: usize, layout: SplitLayout) -> Vec<[u32; 4]> {
    let [width, height] = size.map(|n| n.max(1));
    let divided = match layout {
        SplitLayout::TopBottom => height,
        SplitLayout::LeftRight => width,
    };
    if players < 2 || divided < GAP + 2 {
        return vec![[0, 0, width, height]; players.max(1)];
    }
    let half = (divided - GAP) / 2;
    match layout {
        SplitLayout::TopBottom => vec![[0, 0, width, half], [0, height - half, width, half]],
        SplitLayout::LeftRight => vec![[0, 0, half, height], [width - half, 0, half, height]],
    }
}

/// [`views`] as fractions of the window.
pub(crate) fn areas(
    size: [u32; 2],
    players: usize,
    layout: SplitLayout,
) -> [[f32; 4]; MAX_PLAYERS] {
    let [width, height] = size.map(|n| n.max(1) as f32);
    let views = views(size, players, layout);
    std::array::from_fn(|index| {
        let [x, y, w, h] = views.get(index).copied().unwrap_or(views[0]);
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        [x / width, y / height, w / width, h / height]
    })
}

/// The original magnifies views stacked above each other by this much. The
/// value is its confirmed two-player view scale; that it applies to the picture
/// is inferred from static reading.
const STACKED_SCALE: f32 = 1.5;
/// Authored: a half-width view gains as much height as it loses width.
const BESIDE_SCALE: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// How much a half is magnified, as a ratio of tangents. Both functions below
/// read it, so a phone undoes exactly the split in use.
fn split_scale(layout: SplitLayout) -> f32 {
    match layout {
        SplitLayout::TopBottom => STACKED_SCALE,
        SplitLayout::LeftRight => BESIDE_SCALE,
    }
}

/// The vertical field of view of a half. A stacked one is shorter than a full
/// screen's and about a third wider.
pub(crate) fn split_fov(degrees: f32, layout: SplitLayout) -> f32 {
    let half = (degrees.to_radians() * 0.5).tan() / split_scale(layout);
    (half.atan() * 2.).to_degrees()
}

/// Undoes [`split_fov`] for a player's view on a screen of its own.
pub(crate) fn whole_fov(degrees: f32, layout: SplitLayout) -> f32 {
    let half = (degrees.to_radians() * 0.5).tan() * split_scale(layout);
    (half.atan() * 2.).to_degrees()
}

#[cfg(test)]
#[path = "tests/split.rs"]
mod tests;
