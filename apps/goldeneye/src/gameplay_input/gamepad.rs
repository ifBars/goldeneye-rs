//! A generic SDL gamepad (Xbox, PlayStation, Switch Pro, …) as a Classic
//! Controller, through the port's configurable bindings.
use super::bindings::{GamepadBindings, PadButton};
use super::devices::{AXIS_MAX, PadSnapshot};
use ge_core::input::{ClassicStatus, DeviceType, RemoteExtension, RemoteStatus};

pub struct Gamepad {
    bindings: GamepadBindings,
    previous_hold: u32,
    focused: bool,
}

impl Gamepad {
    /// A fresh device starts with nothing held, so a reconnect reports a new
    /// press.
    pub fn new(bindings: GamepadBindings) -> Self {
        Self {
            bindings,
            previous_hold: 0,
            focused: true,
        }
    }

    #[cfg(any(windows, test))]
    pub fn set_bindings(&mut self, bindings: &GamepadBindings) {
        if self.bindings != *bindings {
            self.bindings = bindings.clone();
        }
    }

    /// Background polling must not steer or fire. Keep the connection while
    /// producing a neutral sample, including one release edge for held buttons.
    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn sample(&mut self, pad: &PadSnapshot) -> RemoteStatus {
        let neutral = PadSnapshot::default();
        let pad = if self.focused { pad } else { &neutral };
        let threshold = self.bindings.trigger_threshold;
        let triggers = pad.triggers.map(trigger_byte);
        let hold = self
            .bindings
            .buttons
            .iter()
            .filter(|(button, _)| {
                self.focused
                    && match button.sdl_button() {
                        Some(index) => pad.held(index),
                        None if *button == PadButton::LeftTrigger => triggers[0] >= threshold,
                        None => triggers[1] >= threshold,
                    }
            })
            .fold(0, |acc, (_, classic)| acc | classic.kpad_bit());
        let changed = hold ^ self.previous_hold;
        let classic = ClassicStatus {
            hold,
            trigger: hold & changed,
            release: self.previous_hold & changed,
            left_stick: stick(pad.left, self.bindings.left_dead_zone),
            right_stick: stick(pad.right, self.bindings.right_dead_zone),
        };
        self.previous_hold = hold;
        RemoteStatus {
            hold: 0,
            trigger: 0,
            release: 0,
            device: DeviceType::Classic,
            extension: RemoteExtension::Classic(classic),
            pointer: [0.0; 2],
            pointer_valid: 0,
            error: 0,
        }
    }
}

/// SDL trigger travel (0..=32767) on the 0..=255 scale the binding threshold
/// uses.
pub(super) fn trigger_byte(value: i16) -> u8 {
    let clamped = i32::from(value.max(0));
    ((clamped * 255 + i32::from(AXIS_MAX) / 2) / i32::from(AXIS_MAX)) as u8
}

/// Radial dead zone, rescaled so the output starts at zero at the dead-zone
/// edge and reaches unit length at full travel. Input is SDL's (y positive
/// down); output is y positive up.
pub(super) fn stick([x, y]: [i16; 2], dead_zone: u16) -> [f32; 2] {
    const FULL: f32 = 32767.0;
    let v = [f32::from(x).max(-FULL), -f32::from(y).max(-FULL)];
    let length = v[0].hypot(v[1]);
    let dead = f32::from(dead_zone).min(FULL - 1.0);
    if length <= dead {
        return [0.0; 2];
    }
    let scaled = ((length - dead) / (FULL - dead)).min(1.0);
    v.map(|c| c / length * scaled)
}

#[cfg(test)]
#[path = "tests/gamepad.rs"]
mod tests;
