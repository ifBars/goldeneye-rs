//! Keyboard and mouse as a Wii Remote with Nunchuk.
use super::bindings::{Input, KeyboardBindings};
use ge_core::input::{DeviceType, RemoteExtension, RemoteStatus};
use std::collections::HashSet;
use winit::{event::MouseButton, keyboard::KeyCode};

/// Accumulates window events between frames and emits one KPAD-shaped
/// sample per frame.
pub struct KeyboardMouse {
    bindings: KeyboardBindings,
    down: HashSet<Input>,
    /// Cursor in physical pixels and the window size it was measured in.
    cursor: Option<([f64; 2], [u32; 2])>,
    focused: bool,
    previous_hold: u32,
}

impl KeyboardMouse {
    pub fn new(bindings: KeyboardBindings) -> Self {
        Self {
            bindings,
            down: HashSet::new(),
            cursor: None,
            focused: true,
            previous_hold: 0,
        }
    }

    pub fn key(&mut self, key: KeyCode, pressed: bool) {
        self.set(Input::Key(key), pressed);
    }

    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool) {
        self.set(Input::Mouse(button), pressed);
    }

    pub fn cursor_moved(&mut self, position: [f64; 2], window_size: [u32; 2]) {
        if self.focused {
            self.cursor = Some((position, window_size));
        }
    }

    pub fn cursor_left(&mut self) {
        self.cursor = None;
    }

    /// Losing focus releases everything: Windows does not deliver key-up
    /// events for keys released while another window is focused.
    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.down.clear();
            self.cursor = None;
        }
    }

    fn set(&mut self, input: Input, pressed: bool) {
        if pressed && self.focused {
            self.down.insert(input);
        } else {
            self.down.remove(&input);
        }
    }

    fn any(&self, inputs: &[Input]) -> bool {
        inputs.iter().any(|input| self.down.contains(input))
    }

    /// One frame's sample. Diagonal stick input is scaled to unit length so
    /// it stays inside the physical stick's travel.
    pub fn sample(&mut self) -> RemoteStatus {
        let hold = self
            .bindings
            .buttons
            .iter()
            .filter(|(input, _)| self.down.contains(input))
            .fold(0, |acc, (_, button)| acc | button.kpad_bit());
        let mut status = RemoteStatus::from_hold(hold, self.previous_hold, DeviceType::Nunchuk);
        self.previous_hold = hold;
        let keys = &self.bindings.nunchuk_stick;
        let axis = |negative: bool, positive: bool| f32::from(positive) - f32::from(negative);
        let mut stick = [
            axis(self.any(&keys.left), self.any(&keys.right)),
            axis(self.any(&keys.down), self.any(&keys.up)),
        ];
        let length = stick[0].hypot(stick[1]);
        if length > 1.0 {
            stick = stick.map(|v| v / length);
        }
        status.extension = RemoteExtension::Nunchuk { stick };
        if let Some((position, size)) = self.cursor.filter(|_| self.focused) {
            let inside = (0..2).all(|i| position[i] >= 0.0 && position[i] < f64::from(size[i]));
            if inside && size.iter().all(|&s| s > 0) {
                status.pointer =
                    std::array::from_fn(|i| (position[i] / f64::from(size[i]) * 2.0 - 1.0) as f32);
                status.pointer_valid = 1;
            }
        }
        status
    }
}

#[cfg(test)]
#[path = "tests/keyboard.rs"]
mod tests;
