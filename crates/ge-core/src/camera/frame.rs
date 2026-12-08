//! One scheduled handler update (0x8025d590) in source order: source
//! evaluation, periodic shake, view up, proximity jitter, then view commit.
use super::CameraUnresolved;
use super::handler::{CameraHandler, PlayerCameraSource, SourceEvaluation, evaluate_source};
use super::shake::{
    PROXIMITY_SOURCE_COUNT, ProximityJitter, apply_periodic_shake, apply_proximity_jitter,
};
use super::vector::Vec3;
use super::view::{CameraView, build_view_up};
use crate::mission::source_rng::{Budget, SourceRngOwner};

pub struct CameraFrameInputs<'a> {
    /// `None` when no user owns this handler or the user has no player; the
    /// source update then writes nothing.
    pub source: Option<&'a PlayerCameraSource>,
    /// Unsigned global frame word read by the periodic shake.
    pub frame_counter: u32,
    /// Committed view eye from the previous update (view +0x18).
    pub previous_view_eye: Vec3,
    pub proximity_intensities: [Option<f32>; PROXIMITY_SOURCE_COUNT],
    pub rng: &'a mut SourceRngOwner,
    pub rng_budget: Budget,
    /// Render camera FOV (+0x32c) before this update; kept when no source
    /// writes it.
    pub previous_fov_degrees: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraFrame {
    pub handler: CameraHandler,
    pub source: Option<SourceEvaluation>,
    pub jitter: ProximityJitter,
    /// Committed view; `fov_degrees` comes from the render camera.
    pub view: CameraView,
}

/// Run one handler update. On error the caller keeps its previous handler
/// and view state; partially computed values are not published.
pub fn update_camera_frame(
    handler: &CameraHandler,
    inputs: CameraFrameInputs<'_>,
) -> Result<CameraFrame, CameraUnresolved> {
    if handler.mode == 10 {
        return Err(CameraUnresolved::HandlerMode10);
    }
    let mut next = *handler;
    let mut fov = inputs.previous_fov_degrees;
    let source = match inputs.source {
        Some(source) => {
            let evaluation = evaluate_source(handler, source)?;
            next.eye = evaluation.eye;
            next.target = evaluation.target;
            next.roll = evaluation.roll;
            if evaluation.render_camera_fov_degrees.is_some() {
                fov = evaluation.render_camera_fov_degrees;
            }
            Some(evaluation)
        }
        None => None,
    };
    apply_periodic_shake(&mut next, inputs.frame_counter);
    let up = build_view_up(
        next.eye,
        next.target,
        next.roll,
        next.extra_roll,
        next.fixed_up,
    );
    let jitter = apply_proximity_jitter(
        next.target,
        inputs.previous_view_eye,
        &inputs.proximity_intensities,
        inputs.rng,
        inputs.rng_budget,
    )
    .map_err(|_| CameraUnresolved::NonFinite("source RNG budget exhausted"))?;
    next.target = jitter.target;
    let fov_degrees = fov.ok_or(CameraUnresolved::MissingRenderCamera)?;
    let view = CameraView {
        eye: next.eye,
        target: next.target,
        up,
        fov_degrees,
    };
    let finite = view
        .eye
        .iter()
        .chain(&view.target)
        .chain(&view.up)
        .all(|v| v.is_finite());
    if !finite {
        return Err(CameraUnresolved::NonFinite("committed camera view"));
    }
    Ok(CameraFrame {
        handler: next,
        source,
        jitter,
        view,
    })
}
