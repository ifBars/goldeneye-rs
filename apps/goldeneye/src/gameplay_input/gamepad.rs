//! An XInput-layout gamepad as a Classic Controller.
use super::bindings::GamepadBindings;
use ge_core::input::{ClassicStatus, DeviceType, RemoteExtension, RemoteStatus};

/// The fields of `XINPUT_GAMEPAD`, as polled by a backend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XInputGamepad {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

pub struct Gamepad {
    bindings: GamepadBindings,
    previous_hold: u32,
    focused: bool,
}

impl Gamepad {
    pub fn new(bindings: GamepadBindings) -> Self {
        Self {
            bindings,
            previous_hold: 0,
            focused: true,
        }
    }

    /// Background polling must not steer or fire. Keep the connection while
    /// producing a neutral sample, including one release edge for held buttons.
    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// `None` means no pad is connected; the channel then has no sample.
    pub fn sample(&mut self, state: Option<XInputGamepad>) -> Option<RemoteStatus> {
        let Some(pad) = state else {
            self.previous_hold = 0;
            return None;
        };
        let pad = if self.focused {
            pad
        } else {
            XInputGamepad::default()
        };
        let threshold = self.bindings.trigger_threshold;
        let hold = self
            .bindings
            .buttons
            .iter()
            .filter(|(button, _)| {
                self.focused
                    && match button.xinput_bit() {
                        Some(bit) => pad.buttons & bit != 0,
                        None if *button == super::bindings::PadButton::LeftTrigger => {
                            pad.left_trigger >= threshold
                        }
                        None => pad.right_trigger >= threshold,
                    }
            })
            .fold(0, |acc, (_, classic)| acc | classic.kpad_bit());
        let changed = hold ^ self.previous_hold;
        let classic = ClassicStatus {
            hold,
            trigger: hold & changed,
            release: self.previous_hold & changed,
            left_stick: stick(pad.thumb_lx, pad.thumb_ly, self.bindings.left_dead_zone),
            right_stick: stick(pad.thumb_rx, pad.thumb_ry, self.bindings.right_dead_zone),
        };
        self.previous_hold = hold;
        Some(RemoteStatus {
            hold: 0,
            trigger: 0,
            release: 0,
            device: DeviceType::Classic,
            extension: RemoteExtension::Classic(classic),
            pointer: [0.0; 2],
            pointer_valid: 0,
            error: 0,
        })
    }
}

/// Radial dead zone, rescaled so the output starts at zero at the dead-zone
/// edge and reaches unit length at full travel. Y stays positive up.
fn stick(x: i16, y: i16, dead_zone: u16) -> [f32; 2] {
    const FULL: f32 = 32767.0;
    let v = [f32::from(x).max(-FULL), f32::from(y).max(-FULL)];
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
