//! Phones as gamepads.
//!
//! `ge_phone` receives the controls; this module turns each phone into one
//! more generic pad in the pumped [`ChannelFrame`], so menus and device rules
//! treat it like any other. A native extension, off unless the player asks.
use super::{
    bindings::{Bindings, GamepadBindings},
    devices::{AXIS_MAX, ChannelFrame, Family, Mapper, PadSnapshot, button},
};
use ge_phone::{Button, PadState, PhonePad};
use std::collections::BTreeMap;

/// The page's buttons in SDL terms. Triggers are analog there.
const BUTTONS: [(Button, u8); 14] = [
    (Button::South, button::SOUTH),
    (Button::East, button::EAST),
    (Button::West, button::WEST),
    (Button::North, button::NORTH),
    (Button::LeftShoulder, button::LEFT_SHOULDER),
    (Button::RightShoulder, button::RIGHT_SHOULDER),
    (Button::Back, button::BACK),
    (Button::Start, button::START),
    (Button::LeftStick, button::LEFT_STICK),
    (Button::RightStick, button::RIGHT_STICK),
    (Button::DpadUp, button::DPAD_UP),
    (Button::DpadDown, button::DPAD_DOWN),
    (Button::DpadLeft, button::DPAD_LEFT),
    (Button::DpadRight, button::DPAD_RIGHT),
];

struct Phone {
    channel: usize,
    mapper: Mapper,
    /// The drag total last read from the server, and the part of it that
    /// happened while the window had focus.
    read: [f64; 2],
    motion: [f64; 2],
}

/// Keeps each phone on one channel and its button edges between frames.
pub struct Phones {
    phones: BTreeMap<u32, Phone>,
    bindings: GamepadBindings,
}

impl Default for Phones {
    fn default() -> Self {
        Self {
            phones: BTreeMap::new(),
            // The page labels its buttons by action, so a pad rebinding must
            // not move them, and it applies its own dead zone.
            bindings: GamepadBindings {
                left_dead_zone: 0,
                right_dead_zone: 0,
                ..Bindings::default().gamepad
            },
        }
    }
}

impl Phones {
    /// Adds the phones to a frame that already holds the real gamepads. Real
    /// gamepads fill channels from 0, so phones take the last free one and give
    /// way when a gamepad arrives there.
    pub fn plug_in(&mut self, pads: &[PhonePad], frame: &mut ChannelFrame, focused: bool) {
        self.phones.retain(|id, _| pads.iter().any(|p| p.id == *id));
        for pad in pads {
            let free = |channel: usize| frame.samples[channel].is_none();
            let kept = self.phones.get(&pad.id).map(|phone| phone.channel);
            let Some(channel) = kept
                .filter(|&channel| free(channel))
                .or_else(|| (0..4).rev().find(|&channel| free(channel)))
            else {
                self.phones.remove(&pad.id);
                continue;
            };
            let phone = self.phones.entry(pad.id).or_insert_with(|| Phone {
                channel,
                mapper: Mapper::new(Family::ClassicLayout, &self.bindings),
                read: pad.state.motion,
                motion: [0.; 2],
            });
            phone.channel = channel;
            phone.mapper.focus(focused);
            let snapshot = if focused {
                snapshot(&pad.state)
            } else {
                PadSnapshot::default()
            };
            frame.samples[channel] = Some(phone.mapper.sample(&snapshot));
            frame.families[channel] = Some(Family::ClassicLayout);
            frame.instances[channel] = Some(pad.id);
            frame.snapshots[channel] = Some(snapshot);
            if focused {
                for (axis, total) in phone.motion.iter_mut().enumerate() {
                    *total += pad.state.motion[axis] - phone.read[axis];
                }
            }
            phone.read = pad.state.motion;
            frame.motion[channel] = Some(phone.motion);
        }
    }
}

fn snapshot(state: &PadState) -> PadSnapshot {
    let trigger = |button| if state.held(button) { AXIS_MAX } else { 0 };
    let mut pad = PadSnapshot {
        left: state.stick,
        triggers: [trigger(Button::LeftTrigger), trigger(Button::RightTrigger)],
        ..PadSnapshot::default()
    };
    for (from, to) in BUTTONS {
        if state.held(from) {
            pad = pad.with(&[to]);
        }
    }
    pad
}

#[cfg(test)]
#[path = "tests/phone.rs"]
mod tests;
