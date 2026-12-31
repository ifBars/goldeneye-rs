//! How a dual-analog player's right stick turns the view, with the original
//! aim assist (`8010c420`, `8010c880`).
use crate::gameplay_input::aim::{AimInput, StickSettings};
use ge_core::input::{AssistInputs, LOOK_GAIN, TurnSettings, yaw_input, yaw_step};

/// The narrowest view, against the ordinary one, that leaves the aimed turn
/// speeds alone. The original scales them by the gun's zoom with numbers that
/// have not been read, so slowing for scopes is a native stand-in.
const FULL_SPEED_ZOOM: f32 = 0.7;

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
    let scope = (aim.sights.zoom / FULL_SPEED_ZOOM).min(1.);
    let speeds = if aim.sights.aiming {
        aimed.map(|speed| speed * scope)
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
