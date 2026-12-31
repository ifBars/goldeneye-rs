//! A player's health in a mission. It recovers as in a match. What follows a
//! death is authored: the original ends the mission.
use crate::versus::{Regeneration, Rules};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vitals {
    health: f32,
    since_damage: f32,
    /// Time until the player returns, while dead.
    returns: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitalsEvent {
    Died,
    /// Place the player at the start of the level with full health.
    Returned,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            health: 1.,
            since_damage: 0.,
            returns: None,
        }
    }
}

impl Vitals {
    /// Fraction of full health, 0 to 1.
    pub fn health(&self) -> f32 {
        self.health
    }

    pub fn alive(&self) -> bool {
        self.returns.is_none()
    }

    /// One frame: its damage, as a fraction of full health, then the time.
    pub fn step(&mut self, damage: f32, seconds: f32) -> Option<VitalsEvent> {
        let [damage, seconds] =
            [damage, seconds].map(|value| if value.is_finite() { value.max(0.) } else { 0. });
        if let Some(left) = &mut self.returns {
            *left -= seconds;
            if *left > 0. {
                return None;
            }
            *self = Self::default();
            return Some(VitalsEvent::Returned);
        }
        if damage > 0. {
            self.since_damage = 0.;
            self.health = (self.health - damage).max(0.);
            if self.health <= 0.001 {
                self.health = 0.;
                self.returns = Some(Rules::DEFAULT.respawn_seconds);
                return Some(VitalsEvent::Died);
            }
            return None;
        }
        let before = self.since_damage;
        self.since_damage += seconds;
        if let Some(Regeneration {
            delay_seconds,
            per_second,
        }) = Rules::DEFAULT.regeneration
        {
            // Only the part of this step past the delay restores health.
            let active = (self.since_damage - delay_seconds.max(before)).max(0.);
            self.health = (self.health + per_second * active).min(1.);
        }
        None
    }
}
