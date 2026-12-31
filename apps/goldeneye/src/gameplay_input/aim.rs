//! Aiming styles: how the mouse and sticks turn into aim.
//!
//! `Original` keeps the reconstructed path, where the mouse cursor stands for
//! the Wii Remote pointer. `Centred` and `Free` are native extensions and
//! read relative mouse motion instead (see `docs/aiming.md`).
use ge_core::input::FreeAim;
use serde::Serialize;

/// Mouse travel per count at sensitivity 1: 0.04 degrees, so a full turn takes
/// about 29 cm at 800 counts per inch.
pub const RADIANS_PER_COUNT: f64 = 0.04 * std::f64::consts::PI / 180.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum AimStyle {
    /// The cursor's distance from the screen centre turns the view.
    #[default]
    Original,
    /// The aim point stays in the middle of the screen.
    Centred,
    /// The aim point moves inside a zone and the view follows at its edge.
    Free,
}

impl AimStyle {
    pub const fn next(self) -> Self {
        match self {
            Self::Original => Self::Centred,
            Self::Centred => Self::Free,
            Self::Free => Self::Original,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Centred => "centred",
            Self::Free => "free",
        }
    }

    /// `None` for the original path.
    pub const fn tuning(self, stick: bool) -> Option<FreeAim> {
        match (self, stick) {
            (Self::Original, _) => None,
            (Self::Centred, _) => Some(FreeAim::CENTRED),
            (Self::Free, false) => Some(FreeAim::MOUSE),
            (Self::Free, true) => Some(FreeAim::STICK),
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
    /// Width over height of the view this player sees.
    pub aspect: f32,
}

impl Default for AimInput {
    fn default() -> Self {
        Self {
            mode: 0,
            style: AimStyle::default(),
            motion: [0.; 2],
            aspect: 4. / 3.,
        }
    }
}
