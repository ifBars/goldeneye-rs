//! Keyboard and mouse as a Wii Remote with Nunchuk.
use super::bindings::{Input, KeyboardBindings};
use ge_core::input::{DeviceType, RemoteExtension, RemoteStatus};
use std::collections::HashSet;
use winit::{event::MouseButton, keyboard::KeyCode};

/// Fraction of the window the cursor must travel to count as deliberate use.
const CURSOR_TRAVEL: f64 = 0.05;
/// Mouse counts that count as deliberate use while the cursor is captured.
const MOTION_TRAVEL: f64 = 50.;

/// Use of the keyboard and mouse since the last query.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Activity {
    #[default]
    None,
    Cursor,
    Press,
}

/// Where a held pointer may move, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeldPointer {
    /// x, y, width and height.
    pub area: [u32; 4],
    pub window: [u32; 2],
    /// Pixels per mouse count.
    pub speed: f64,
}

/// Accumulates window events between frames and emits one KPAD-shaped
/// sample per frame.
pub struct KeyboardMouse {
    bindings: KeyboardBindings,
    down: HashSet<Input>,
    /// Presses no mission frame has read yet. They count as held, so a click
    /// shorter than a frame is not lost.
    unread: HashSet<Input>,
    /// The part of `unread` in the request the mission is working on.
    sent: HashSet<Input>,
    /// Cursor in physical pixels and the window size it was measured in.
    cursor: Option<([f64; 2], [u32; 2])>,
    /// The area a held pointer stays inside; see `hold_pointer`.
    held: Option<HeldPointer>,
    focused: bool,
    previous_hold: u32,
    activity: Activity,
    /// Window fraction where the cursor last counted as used.
    cursor_anchor: Option<[f64; 2]>,
    /// Raw mouse counts since the start, x right and y down.
    motion: [f64; 2],
    /// `motion` when it last counted as used.
    motion_anchor: [f64; 2],
}

impl KeyboardMouse {
    pub fn new(bindings: KeyboardBindings) -> Self {
        Self {
            bindings,
            down: HashSet::new(),
            unread: HashSet::new(),
            sent: HashSet::new(),
            cursor: None,
            held: None,
            focused: true,
            previous_hold: 0,
            activity: Activity::None,
            cursor_anchor: None,
            motion: [0.; 2],
            motion_anchor: [0.; 2],
        }
    }

    /// Changes the keys without letting go of the ones held down.
    pub fn set_bindings(&mut self, bindings: &KeyboardBindings) {
        if self.bindings != *bindings {
            self.bindings = bindings.clone();
        }
    }

    pub fn key(&mut self, key: KeyCode, pressed: bool) {
        self.set(Input::Key(key), pressed);
    }

    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool) {
        self.set(Input::Mouse(button), pressed);
    }

    pub fn cursor_moved(&mut self, position: [f64; 2], window_size: [u32; 2]) {
        if self.focused && self.held.is_none() {
            self.cursor = Some((position, window_size));
            let at = std::array::from_fn(|i| position[i] / f64::from(window_size[i].max(1)));
            let anchor = *self.cursor_anchor.get_or_insert(at);
            if (0..2).any(|i| (at[i] - anchor[i]).abs() >= CURSOR_TRAVEL) {
                self.cursor_anchor = Some(at);
                self.activity = self.activity.max(Activity::Cursor);
            }
        }
    }

    /// Raw motion while the window holds the cursor.
    pub fn mouse_moved(&mut self, counts: [f64; 2]) {
        if !self.focused || !counts.iter().all(|count| count.is_finite()) {
            return;
        }
        for (total, count) in self.motion.iter_mut().zip(counts) {
            *total += count;
        }
        if let (Some(held), Some((position, _))) = (self.held, &mut self.cursor) {
            for axis in 0..2 {
                let start = f64::from(held.area[axis]);
                // The far edge itself belongs to the next view.
                let end = start + f64::from(held.area[axis + 2].max(1)) - 1.;
                position[axis] = (position[axis] + counts[axis] * held.speed).clamp(start, end);
            }
        }
        if (0..2).any(|i| (self.motion[i] - self.motion_anchor[i]).abs() >= MOTION_TRAVEL) {
            self.motion_anchor = self.motion;
            self.activity = self.activity.max(Activity::Cursor);
        }
    }

    /// Total raw mouse counts, x right and y down.
    pub fn motion(&self) -> [f64; 2] {
        self.motion
    }

    pub fn cursor_left(&mut self) {
        if self.held.is_none() {
            self.cursor = None;
        }
    }

    /// While the window holds the cursor, raw motion moves a pointer inside
    /// `held`, starting from its middle. `None` returns to the real cursor.
    /// Repeating the same area leaves the pointer where it is.
    pub fn hold_pointer(&mut self, held: Option<HeldPointer>) {
        let area = |held: Option<HeldPointer>| held.map(|held| (held.area, held.window));
        if area(held) != area(self.held) {
            self.cursor = held.map(|held| {
                let [x, y, width, height] = held.area.map(f64::from);
                ([x + width * 0.5, y + height * 0.5], held.window)
            });
        }
        self.held = held;
    }

    /// Losing focus releases everything: Windows does not deliver key-up
    /// events for keys released while another window is focused.
    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.down.clear();
            self.forget_unread();
            self.cursor = None;
            self.held = None;
        }
    }

    fn set(&mut self, input: Input, pressed: bool) {
        if pressed && self.focused {
            // Key repeats are not fresh presses.
            if self.down.insert(input) {
                self.activity = Activity::Press;
                self.unread.insert(input);
            }
        } else {
            self.down.remove(&input);
        }
    }

    /// The latest sample went to the mission.
    pub fn sample_sent(&mut self) {
        self.sent.clone_from(&self.unread);
    }

    /// A mission frame read the sample that was sent.
    pub fn sample_read(&mut self) {
        for input in self.sent.drain() {
            self.unread.remove(&input);
        }
    }

    /// Drops presses made while no mission runs.
    pub fn forget_unread(&mut self) {
        self.unread.clear();
        self.sent.clear();
    }

    /// Reports and clears the activity since the last call.
    pub fn take_activity(&mut self) -> Activity {
        std::mem::take(&mut self.activity)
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
            .filter(|(input, _)| self.down.contains(input) || self.unread.contains(input))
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
