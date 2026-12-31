//! Guns whose one round is several bullets.
use super::scatter;
use serde::Serialize;

/// Each pellet turns this much further around the aim line than the last, in
/// whole turns, plus up to as much again.
const TURN: f32 = 1. / 8.;

/// How a round leaves the gun. Every pellet does the gun's whole damage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pellets {
    pub count: u32,
    /// Widest angle between a pellet and the shot's own line, in radians.
    pub cone: f32,
}

impl Pellets {
    /// An ordinary bullet.
    pub const ONE: Self = Self { count: 1, cone: 0. };
}

/// A shot whose pellets are leaving, one in each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spray {
    left: u32,
    cone: f32,
    /// The gun's own inaccuracy moves the whole shot.
    spread: f32,
    aside: [f32; 2],
    /// Where around the line the last pellet went, in turns.
    around: Option<f32>,
}

impl Spray {
    /// `draws` are random numbers from 0 to 1, here and in [`Self::next`].
    pub fn new(pellets: Pellets, spread: f32, draws: [f32; 2]) -> Self {
        Self {
            left: pellets.count,
            cone: pellets.cone,
            spread,
            aside: draws,
            around: None,
        }
    }

    /// The way this frame's pellet leaves for a player aiming along the unit
    /// `aim`. `None` once all have left.
    pub fn next(&mut self, aim: [f32; 3], draws: [f32; 2]) -> Option<[f32; 3]> {
        self.left = self.left.checked_sub(1)?;
        let around = self
            .around
            .map_or(draws[1], |last| (last + TURN * (1. + draws[1])).fract());
        self.around = Some(around);
        let line = scatter(aim, self.spread, self.aside);
        Some(scatter(line, self.cone, [draws[0], around]))
    }
}
