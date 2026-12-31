//! What one player's own display shows in a match: the reticle's size, hit
//! and damage marks, messages, the scoreboard and the radar.
//!
//! Timings, limits and curves follow the original's, from static reading only;
//! `docs/match-display.md` lists what is inferred or authored. Nothing here
//! draws, reads a device or knows the level.
mod health;
mod marks;
mod messages;
mod radar;
mod reticle;

pub use health::{Ring, low_health_opacity, ring};
pub use marks::DamageMark;
pub use messages::{Kill, MESSAGE_LINES};
pub use radar::{Blip, Contact, Elevation, LastShot, RIM};
pub use reticle::{ARM_LENGTH, gap};

use crate::versus::MAX_PLAYERS;
use marks::Marks;
use messages::Messages;

/// Time the scoreboard takes to appear or go away.
const BOARD_FADE_SECONDS: f32 = 0.25;
/// The marker over a hit enemy: how long it holds, then fades.
const HIT_HOLD_SECONDS: f32 = 0.17;
const HIT_FADE_SECONDS: f32 = 0.67;

/// One frame of what happened to a player.
#[derive(Debug, Clone, Copy, Default)]
pub struct Frame<'a> {
    pub seconds: f32,
    /// Accuracy of the gun in hand now, 0 to 1; `None` when unarmed.
    pub accuracy: Option<f32>,
    /// One of the player's shots met an enemy.
    pub hit_enemy: bool,
    /// The player aims at an enemy.
    pub on_enemy: bool,
    pub scoreboard: bool,
    /// World headings, in radians, toward those who hurt the player.
    pub hurt_from: &'a [f32],
    /// Everyone's deaths this frame.
    pub kills: &'a [Kill],
    /// The enemies to mark on the radar, by slot.
    pub enemies: [Option<Contact>; MAX_PLAYERS],
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Display {
    accuracy: Option<f32>,
    on_enemy: bool,
    since_hit: Option<f32>,
    marks: Marks,
    messages: Messages,
    board: f32,
    enemies: [Option<Contact>; MAX_PLAYERS],
}

impl Display {
    pub fn step(&mut self, frame: &Frame) {
        let seconds = if frame.seconds.is_finite() {
            frame.seconds.max(0.)
        } else {
            0.
        };
        self.accuracy = frame.accuracy;
        self.on_enemy = frame.on_enemy;
        self.since_hit = if frame.hit_enemy {
            Some(0.)
        } else {
            self.since_hit
                .map(|since| since + seconds)
                .filter(|since| *since < HIT_HOLD_SECONDS + HIT_FADE_SECONDS)
        };
        self.marks.step(frame.hurt_from, seconds);
        self.messages.step(frame.kills, seconds);
        let toward = if frame.scoreboard { 1. } else { -1. };
        self.board = (self.board + toward * seconds / BOARD_FADE_SECONDS).clamp(0., 1.);
        self.enemies = frame.enemies;
    }

    /// Clears what belonged to the last life.
    pub fn respawn(&mut self) {
        *self = Self {
            messages: self.messages,
            board: self.board,
            ..Self::default()
        };
    }

    /// Distance from the reticle's centre to its arms, as a fraction of the
    /// view's height; `None` when unarmed.
    pub fn reticle_gap(&self) -> Option<f32> {
        self.accuracy.map(gap)
    }

    pub fn on_enemy(&self) -> bool {
        self.on_enemy
    }

    /// Opacity of the marker for a shot that hit an enemy.
    pub fn hit_opacity(&self) -> f32 {
        self.since_hit.map_or(0., |since| {
            (1. - (since - HIT_HOLD_SECONDS) / HIT_FADE_SECONDS).clamp(0., 1.)
        })
    }

    pub fn damage_marks(&self) -> impl Iterator<Item = DamageMark> + '_ {
        self.marks.iter()
    }

    /// Recent kills, oldest first, each with its opacity.
    pub fn kills(&self) -> impl Iterator<Item = (Kill, f32)> + '_ {
        self.messages.iter()
    }

    pub fn scoreboard_opacity(&self) -> f32 {
        self.board
    }

    pub fn blips(&self) -> impl Iterator<Item = Blip> + '_ {
        radar::blips(&self.enemies)
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
