//! The reticle opens and closes with the accuracy of the next shot.

/// Side of a reticle arm's square picture, as a fraction of the view's height.
pub const ARM_LENGTH: f32 = 0.032;
const OPEN_GAP: f32 = 0.295;
const GAP_PER_ACCURACY: f32 = 0.282;

/// Distance from the centre to an arm's inner edge for an accuracy from 0 to 1.
pub fn gap(accuracy: f32) -> f32 {
    OPEN_GAP - GAP_PER_ACCURACY * accuracy.clamp(0., 1.)
}
