//! Aiming down sights: how far a player has raised the gun, and the zoom.

const RAISE_SECONDS: f32 = 0.24;
const LOWER_SECONDS: f32 = 0.2;
/// View angle without aiming, top to bottom, in degrees.
pub const HIP_VIEW_DEGREES: f32 = 49.;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sights {
    aiming: bool,
    /// 0 at the hip, 1 fully aimed, moving evenly.
    raised: f32,
    /// The aimed view angle of the gun last aimed with.
    aimed_degrees: f32,
}

impl Sights {
    /// Advances one frame. `aimed_degrees` is the view angle of the gun the
    /// player holds the aim button with, or `None` when not aiming or refused.
    pub fn step(&mut self, aimed_degrees: Option<f32>, dt: f32) {
        let dt = if dt.is_finite() { dt.max(0.) } else { 0. };
        self.aiming = aimed_degrees.is_some();
        self.raised = if let Some(degrees) = aimed_degrees {
            self.aimed_degrees = degrees;
            self.raised + dt / RAISE_SECONDS
        } else {
            self.raised - dt / LOWER_SECONDS
        }
        .clamp(0., 1.);
    }

    /// The player walks at the aiming speed.
    pub fn aiming(&self) -> bool {
        self.aiming
    }

    /// How far the gun is raised, from 0 to 1. Slow at both ends; the
    /// original's exact curve is not known.
    pub fn eased(&self) -> f32 {
        self.raised * self.raised * (3. - 2. * self.raised)
    }

    /// Size of the view over its size at the hip, as a ratio of tangents: 1
    /// when not aiming, smaller when zoomed in.
    pub fn zoom(&self) -> f32 {
        if self.raised <= 0. {
            return 1.;
        }
        let degrees = HIP_VIEW_DEGREES + (self.aimed_degrees - HIP_VIEW_DEGREES) * self.eased();
        let half = |degrees: f32| (degrees.to_radians() * 0.5).tan();
        half(degrees) / half(HIP_VIEW_DEGREES)
    }
}
