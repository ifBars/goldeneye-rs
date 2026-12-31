//! Split-screen layout, a native stand-in: the original's two-player view
//! rectangles and field of view are not reconstructed.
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
    /// Where this player's recent shots landed.
    pub impacts: super::live_weapon::Impacts,
    pub status: super::status::PlayerStatus,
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

/// A half-height view that kept the full vertical angle would be stretched
/// very wide, and one that kept the horizontal angle would be a slit. This
/// shares the change between both. A half-width view is the reverse case.
pub(crate) fn split_fov(degrees: f32, layout: SplitLayout) -> f32 {
    let scale = match layout {
        SplitLayout::TopBottom => std::f32::consts::FRAC_1_SQRT_2,
        SplitLayout::LeftRight => std::f32::consts::SQRT_2,
    };
    let half = (degrees.to_radians() * 0.5).tan() * scale;
    (half.atan() * 2.).to_degrees()
}

#[cfg(test)]
#[path = "tests/split.rs"]
mod tests;
