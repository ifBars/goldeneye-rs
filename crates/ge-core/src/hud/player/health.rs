//! Health has no number or bar in a match: a ring closes in from the edges.

/// Lost health, in points of 100, and the ring's scale there. Straight lines
/// between them are inferred.
const SCALES: [(f32, f32); 5] = [(0., 4.6), (5., 3.16), (9., 2.), (57., 1.22), (89., 0.7)];
const RING_OPACITY: f32 = 0.4;
/// Lost health at which the ring reaches its full opacity.
const RING_FADE: f32 = 5.;
/// Health and opacity of the overlay for a player close to death.
const LOW: [(f32, f32); 3] = [(1., 0.7), (17., 0.2), (35., 0.)];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub scale: f32,
    pub opacity: f32,
}

/// Straight lines through `points`, flat outside them.
fn along(points: &[(f32, f32)], at: f32) -> f32 {
    let last = points[points.len() - 1];
    if at <= points[0].0 {
        return points[0].1;
    }
    points
        .windows(2)
        .find(|pair| at <= pair[1].0)
        .map_or(last.1, |pair| {
            let [(from, low), (to, high)] = [pair[0], pair[1]];
            low + (high - low) * (at - from) / (to - from)
        })
}

/// `None` at full health. `health` is a fraction of full health.
pub fn ring(health: f32) -> Option<Ring> {
    let lost = 100. * (1. - health.clamp(0., 1.));
    (lost > 0.).then(|| Ring {
        scale: along(&SCALES, lost),
        opacity: RING_OPACITY * (lost / RING_FADE).min(1.),
    })
}

pub fn low_health_opacity(health: f32) -> f32 {
    along(&LOW, 100. * health.clamp(0., 1.))
}
