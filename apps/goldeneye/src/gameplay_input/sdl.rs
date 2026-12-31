//! SDL3 gamepad backend.
//!
//! SDL is linked statically and only its gamepad subsystem (with the joystick
//! and event subsystems it needs) is initialised; winit keeps the window,
//! keyboard and mouse. The context lives on the main thread and is pumped
//! once per winit `about_to_wait`. Each pump turns SDL hot-plug events into
//! channel assignments and reads every assigned device into its original
//! record (see `devices.rs` and `wii.rs`).
//!
//! A device SDL does not report, or that this host does not map, produces no
//! sample. Nothing here fabricates a device or a neutral state.
use super::bindings::GamepadBindings;
use super::devices::{
    ChannelFrame, ChannelTable, Family, Hotplug, Identity, Mapper, PadSnapshot, classify,
};
use anyhow::{Result, anyhow};
use sdl3::event::Event;
use sdl3::gamepad::{Axis, Button, Gamepad};
use sdl3::joystick::JoystickId;
use std::collections::BTreeMap;

/// Enables SDL's HIDAPI Wii Remote driver, which SDL leaves off by default.
const HINT_HIDAPI_WII: &str = "SDL_JOYSTICK_HIDAPI_WII";

/// Every SDL gamepad button with its index, in `SDL_GamepadButton` order.
const BUTTONS: [Button; 26] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::Back,
    Button::Guide,
    Button::Start,
    Button::LeftStick,
    Button::RightStick,
    Button::LeftShoulder,
    Button::RightShoulder,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Misc1,
    Button::RightPaddle1,
    Button::LeftPaddle1,
    Button::RightPaddle2,
    Button::LeftPaddle2,
    Button::Touchpad,
    Button::Misc2,
    Button::Misc3,
    Button::Misc4,
    Button::Misc5,
    Button::Misc6,
];

struct Device {
    pad: Gamepad,
    family: Family,
    channel: u8,
    mapper: Mapper,
}

pub struct SdlInput {
    // Field order is drop order: devices close before the subsystems quit.
    devices: BTreeMap<u32, Device>,
    pump: sdl3::EventPump,
    gamepad: sdl3::GamepadSubsystem,
    _sdl: sdl3::Sdl,
    table: ChannelTable,
    bindings: GamepadBindings,
    frame: ChannelFrame,
    /// Start-up connections, reported by the first pump.
    pending: Vec<Hotplug>,
}

impl SdlInput {
    /// Must run on the main thread. Fails without side effects on the
    /// window when SDL cannot start; callers then have no gamepad input.
    pub fn new(bindings: GamepadBindings) -> Result<Self> {
        sdl3::hint::set(HINT_HIDAPI_WII, "1");
        let sdl = sdl3::init().map_err(|e| anyhow!("SDL init: {e}"))?;
        let gamepad = sdl
            .gamepad()
            .map_err(|e| anyhow!("SDL gamepad subsystem: {e}"))?;
        let pump = sdl
            .event_pump()
            .map_err(|e| anyhow!("SDL event pump: {e}"))?;
        let mut input = Self {
            devices: BTreeMap::new(),
            pump,
            gamepad,
            _sdl: sdl,
            table: ChannelTable::default(),
            bindings,
            frame: ChannelFrame::default(),
            pending: Vec::new(),
        };
        // Devices present at start-up. SDL may also queue Added events for
        // them; `connect` ignores ids it already holds.
        let present = input
            .gamepad
            .gamepads()
            .map_err(|e| anyhow!("SDL gamepad list: {e}"))?;
        let mut hotplug = Vec::new();
        for id in present {
            hotplug.extend(input.connect(id));
        }
        input.pending = hotplug;
        Ok(input)
    }

    /// Gives the pad on `channel` its player's bindings.
    pub fn set_bindings(&mut self, channel: u8, bindings: &GamepadBindings) {
        for device in self.devices.values_mut() {
            if device.channel == channel {
                device.mapper.set_bindings(bindings);
            }
        }
    }

    /// Pumps SDL and reads every assigned device. While the window is not
    /// `focused`, connected devices stay assigned but are read as a neutral
    /// snapshot, so held controls produce one release edge and background
    /// input never steers or fires (SDL still delivers it, because this host
    /// gives SDL no window to track focus with).
    pub fn pump(&mut self, focused: bool) -> &ChannelFrame {
        let events: Vec<Event> = self.pump.poll_iter().collect();
        let mut hotplug = std::mem::take(&mut self.pending);
        for event in events {
            match event {
                Event::GamepadAdded { which, .. } => hotplug.extend(self.connect(which)),
                Event::GamepadRemoved { which, .. } => {
                    hotplug.extend(self.disconnect(u32::from(which)))
                }
                _ => {}
            }
        }
        let mut frame = ChannelFrame {
            hotplug,
            ..ChannelFrame::default()
        };
        for (&instance, device) in &mut self.devices {
            device.mapper.focus(focused);
            let snapshot = if focused {
                snapshot(&device.pad)
            } else {
                PadSnapshot::default()
            };
            let channel = device.channel as usize;
            frame.samples[channel] = Some(device.mapper.sample(&snapshot));
            frame.families[channel] = Some(device.family);
            frame.instances[channel] = Some(instance);
            frame.snapshots[channel] = Some(snapshot);
        }
        self.frame = frame;
        &self.frame
    }

    fn connect(&mut self, which: JoystickId) -> Option<Hotplug> {
        let key = u32::from(which);
        if self.devices.contains_key(&key) {
            return None;
        }
        let identity = Identity {
            vendor: self.gamepad.vendor_for_id(which),
            product: self.gamepad.product_for_id(which),
            guid_type_byte: self.gamepad.guid_for_id(which).raw().data[15],
        };
        let Some(family) = classify(identity) else {
            return Some(Hotplug::Unsupported);
        };
        let pad = match self.gamepad.open(which) {
            Ok(pad) => pad,
            // A device that vanished before it opened has no input.
            Err(_) => return None,
        };
        let preferred_port = pad.player_index().and_then(|i| u8::try_from(i).ok());
        let Some(channel) = self.table.assign(key, family, preferred_port) else {
            return Some(Hotplug::Unassigned { family });
        };
        let mapper = Mapper::new(family, &self.bindings);
        self.devices.insert(
            key,
            Device {
                pad,
                family,
                channel,
                mapper,
            },
        );
        Some(Hotplug::Connected { channel, family })
    }

    fn disconnect(&mut self, key: u32) -> Option<Hotplug> {
        self.devices.remove(&key)?;
        let channel = self.table.release(key)?;
        Some(Hotplug::Disconnected { channel })
    }
}

fn snapshot(pad: &Gamepad) -> PadSnapshot {
    let buttons = BUTTONS
        .iter()
        .enumerate()
        .filter(|(_, button)| pad.button(**button))
        .fold(0u32, |acc, (index, _)| acc | 1 << index);
    PadSnapshot {
        buttons,
        left: [pad.axis(Axis::LeftX), pad.axis(Axis::LeftY)],
        right: [pad.axis(Axis::RightX), pad.axis(Axis::RightY)],
        triggers: [pad.axis(Axis::TriggerLeft), pad.axis(Axis::TriggerRight)],
    }
}
