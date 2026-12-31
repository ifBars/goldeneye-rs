//! How a dual-analog player's right stick turns the view, with the original
//! aim assist (`8010c420`, `8010c880`).
use crate::gameplay_input::aim::{AimInput, StickSettings};
use ge_core::{
    combat::HIP_VIEW_DEGREES,
    input::{AssistInputs, LOOK_GAIN, TurnSettings, ZoomScale, yaw_input, yaw_step},
};
use serde::Serialize;

/// The aimed speeds' scale by view angle in degrees (`805e04a8..805e04b4`).
const ZOOM_DEGREES: [f32; 2] = [15., 38.];
const ZOOM_SPEEDS: [f32; 2] = [0.35, 0.78];

/// Frames of a gamepad player with aim assist on, by what the check met first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub(crate) struct AssistChecks {
    /// The player cannot act, or has no view yet.
    pub idle: u64,
    /// No gun ready to fire.
    pub gun: u64,
    /// The other player is dead or absent.
    pub no_enemy: u64,
    /// The aim passes the enemy by.
    pub aside: u64,
    /// The level hides the enemy.
    pub hidden: u64,
    /// Sight tests that failed, which count as hidden.
    pub sight_failures: u64,
    /// The enemy is nearer or farther than assist reaches.
    pub distance: u64,
    pub met: u64,
}

#[derive(Default)]
pub(super) struct StickAim {
    /// Player +0xef4: how far the slowdown near an enemy has faded in.
    weight: f32,
}

pub(super) struct Stick {
    /// The smoothed right stick.
    pub look: [f32; 2],
    pub rates: [f32; 2],
    /// How far the move stick is pushed, from 0 to 1.
    pub push: f32,
    pub position: [f32; 3],
    pub yaw: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct StickTurn {
    pub yaw_velocity: f32,
    pub pitch_rate: f32,
    /// An enemy slows the turn.
    pub slowed: bool,
    /// The view is pulled towards the enemy.
    pub pulled: bool,
}

/// Puts the player's own speeds into the original's turn settings.
pub(super) fn with_speeds(mut settings: TurnSettings, aim: &AimInput) -> TurnSettings {
    let StickSettings { hip, aimed, .. } = aim.stick;
    let speeds = if aim.sights.aiming {
        let half = (HIP_VIEW_DEGREES.to_radians() * 0.5).tan() * aim.sights.zoom;
        let factor = ZoomScale {
            zoom: (half.atan() * 2.).to_degrees(),
            range: ZOOM_DEGREES,
            scale: ZOOM_SPEEDS,
        }
        .factor();
        aimed.map(|speed| speed * factor)
    } else {
        hip
    };
    settings.fields[6..8].copy_from_slice(&speeds);
    settings
}

impl StickAim {
    pub fn turn(&mut self, stick: &Stick, aim: &AimInput, dt: f32) -> StickTurn {
        let input = yaw_input(stick.look[0], 0., LOOK_GAIN, false);
        let step = yaw_step(
            input,
            stick.rates,
            self.weight,
            AssistInputs {
                first_gate: aim.stick.assist,
                second_gate: true,
                target: aim.enemy,
                position: stick.position,
                yaw: stick.yaw,
                aiming: aim.sights.aiming,
                strength: stick.push,
                frame_step: dt,
            },
        );
        self.weight = step.assist.weight.unwrap_or(0.);
        StickTurn {
            yaw_velocity: step.yaw_rate,
            pitch_rate: step.pitch_rate[1],
            slowed: step.assist.in_band,
            pulled: step.assist.assist != 0.,
        }
    }
}

#[cfg(test)]
#[path = "tests/stick_aim.rs"]
mod tests;
