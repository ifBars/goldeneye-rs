//! Aiming styles: how the mouse and sticks turn into aim.
//!
//! `Original` keeps the reconstructed path, where the mouse cursor stands for
//! the Wii Remote pointer. `Centred` is a native extension and reads
//! relative mouse motion instead (see `docs/aiming.md`).
use serde::{Deserialize, Serialize};

/// Mouse travel per count at sensitivity 1: 0.04 degrees, so a full turn takes
/// about 29 cm at 800 counts per inch.
pub const RADIANS_PER_COUNT: f64 = 0.04 * std::f64::consts::PI / 180.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum AimStyle {
    /// The cursor's distance from the screen centre turns the view.
    #[default]
    Original,
    /// Ordinary first-person aiming: the view follows the mouse, and the aim
    /// point stays in the middle of the screen.
    Centred,
}

impl AimStyle {
    pub const fn next(self) -> Self {
        match self {
            Self::Original => Self::Centred,
            Self::Centred => Self::Original,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Centred => "centred",
        }
    }
}

/// Aim settings and mouse motion for one frame request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimInput {
    /// The original pointer aim option.
    pub mode: u8,
    pub style: AimStyle,
    /// Mouse motion since the window opened, in radians, x right and y up. A
    /// running total, because the worker skips some frame requests.
    pub motion: [f64; 2],
    /// The device drags the view, so `motion` turns it whatever the device's
    /// class; a touch controller is otherwise a dual-analog pad.
    pub drag: bool,
    /// Width over height of the view this player sees.
    pub aspect: f32,
    /// How the mission has the player's gun raised. The window leaves it alone.
    pub sights: Raised,
    /// The enemy a dual-analog player's aim assist reacts to. Set by the
    /// mission, like `sights`.
    pub enemy: Option<[f32; 3]>,
    pub stick: StickSettings,
}

/// A player's right-stick settings. Pairs are sideways, then up and down, in
/// the original menu's units: 0.1 to 2 in steps of 0.025.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickSettings {
    pub hip: [f32; 2],
    /// While aiming down the sights.
    pub aimed: [f32; 2],
    /// Pushing up looks down.
    pub invert: bool,
    pub assist: bool,
}

impl Default for StickSettings {
    /// The original's new-profile values.
    fn default() -> Self {
        Self {
            hip: [0.75, 0.3],
            aimed: [0.525, 0.2],
            invert: false,
            assist: true,
        }
    }
}

/// A player aiming down the sights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Raised {
    /// Walks at the aiming speed.
    pub aiming: bool,
    /// Size of the view over its size at the hip. Turning slows with it, so a
    /// target crosses the screen at the same speed.
    pub zoom: f32,
    /// Times every walking speed, for the perk that quickens it.
    pub pace: f32,
}

impl Default for Raised {
    fn default() -> Self {
        Self {
            aiming: false,
            zoom: 1.,
            pace: 1.,
        }
    }
}

impl Default for AimInput {
    fn default() -> Self {
        Self {
            mode: 0,
            style: AimStyle::default(),
            motion: [0.; 2],
            drag: false,
            aspect: 4. / 3.,
            sights: Raised::default(),
            enemy: None,
            stick: StickSettings::default(),
        }
    }
}
