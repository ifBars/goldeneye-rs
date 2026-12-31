//! Host-neutral gamepad snapshots, device families and channel assignment.
//!
//! The SDL backend (`sdl.rs`) reads each open gamepad into a [`PadSnapshot`]
//! and classifies it into a [`Family`]. This module turns snapshots into the
//! device records `ge_core::input` already translates, and assigns devices to
//! the input manager's channels: Wii channels 0..3 carry Remote-shaped
//! records, GameCube channels 4..7 carry PAD-shaped records. Nothing here
//! talks to SDL, so the mapping is testable on every host.
//!
//! Family identities and button positions follow SDL 3.4.20's own drivers
//! (HIDAPI Wii and GameCube adapter mappings). They describe how SDL presents
//! the hardware, not original game behaviour; the original translation rules
//! stay in `ge_core::input`.
use super::{bindings::GamepadBindings, gamepad::Gamepad, wii};
use ge_core::input::{
    ChannelState, ControlDevice, GAMECUBE_CHANNEL_BASE, GameCubeStatus, RemoteFrameContext,
    RemoteStatus, UpdateOutcome,
};

/// SDL gamepad button indices (`SDL_GamepadButton`), used as bit positions in
/// [`PadSnapshot::buttons`]. Positional: south is the bottom face button.
pub mod button {
    pub const SOUTH: u8 = 0;
    pub const EAST: u8 = 1;
    pub const WEST: u8 = 2;
    pub const NORTH: u8 = 3;
    pub const BACK: u8 = 4;
    pub const GUIDE: u8 = 5;
    pub const START: u8 = 6;
    pub const LEFT_STICK: u8 = 7;
    pub const RIGHT_STICK: u8 = 8;
    pub const LEFT_SHOULDER: u8 = 9;
    pub const RIGHT_SHOULDER: u8 = 10;
    pub const DPAD_UP: u8 = 11;
    pub const DPAD_DOWN: u8 = 12;
    pub const DPAD_LEFT: u8 = 13;
    pub const DPAD_RIGHT: u8 = 14;
    pub const MISC3: u8 = 22;
    pub const MISC4: u8 = 23;
    /// `SDL_GAMEPAD_BUTTON_COUNT`.
    pub const COUNT: u8 = 26;
}

/// SDL's full analog travel (`SDL_JOYSTICK_AXIS_MAX`).
pub const AXIS_MAX: i16 = i16::MAX;

/// One polled SDL gamepad state, in SDL's conventions: stick y is positive
/// down, sticks span -32768..=32767 and triggers 0..=32767.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PadSnapshot {
    /// Bit `n` set when SDL gamepad button `n` is held.
    pub buttons: u32,
    pub left: [i16; 2],
    pub right: [i16; 2],
    pub triggers: [i16; 2],
}

impl PadSnapshot {
    pub const fn held(&self, button: u8) -> bool {
        button < button::COUNT && self.buttons & (1 << button) != 0
    }

    pub fn with(mut self, buttons: &[u8]) -> Self {
        for &b in buttons {
            if b < button::COUNT {
                self.buttons |= 1 << b;
            }
        }
        self
    }
}

/// The attachment SDL reports on a Wii Remote (its GUID byte 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WiiAttachment {
    None,
    Nunchuk,
    Classic,
}

/// How a connected gamepad reaches the input manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Xbox, PlayStation, Switch Pro, Wii U Pro and any other SDL-mapped pad:
    /// a Classic Controller record on a Wii channel, through the port's
    /// configurable bindings.
    ClassicLayout,
    /// A GameCube controller behind a USB adapter: a PAD record on a GameCube
    /// channel, with fixed buttons and raw-scaled sticks.
    GameCube,
    /// A Wii Remote through SDL's HIDAPI Wii driver: a Remote record with its
    /// real attachment, with fixed buttons.
    WiiRemote(WiiAttachment),
}

/// Identity fields the backend reads before opening a device.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Identity {
    pub vendor: Option<u16>,
    pub product: Option<u16>,
    /// SDL GUID byte 15. SDL's HIDAPI Nintendo drivers store the attached
    /// controller type there.
    pub guid_type_byte: u8,
}

const VENDOR_NINTENDO: u16 = 0x057e;
const VENDOR_DRAGONRISE: u16 = 0x0079;
const PRODUCT_WII_REMOTE: u16 = 0x0306;
const PRODUCT_WII_REMOTE2: u16 = 0x0330;
const PRODUCT_GAMECUBE_ADAPTER: u16 = 0x0337;
/// DragonRise adapters SDL drives with the same GameCube adapter mapping.
const PRODUCT_DRAGONRISE_ADAPTERS: [u16; 3] = [0x1843, 0x1844, 0x1846];
/// SDL's `EWiiExtensionControllerType` values.
const WII_NONE: u8 = 128;
const WII_NUNCHUK: u8 = 129;
const WII_CLASSIC: u8 = 130;
const WII_U_PRO: u8 = 131;

/// `None` means the device is not supported and gets no channel (for example
/// a Wii Remote whose attachment SDL could not identify). No placeholder
/// device is created for it.
pub fn classify(identity: Identity) -> Option<Family> {
    match (identity.vendor, identity.product) {
        (Some(VENDOR_NINTENDO), Some(PRODUCT_GAMECUBE_ADAPTER)) => Some(Family::GameCube),
        (Some(VENDOR_DRAGONRISE), Some(product))
            if PRODUCT_DRAGONRISE_ADAPTERS.contains(&product) =>
        {
            Some(Family::GameCube)
        }
        (Some(VENDOR_NINTENDO), Some(PRODUCT_WII_REMOTE | PRODUCT_WII_REMOTE2)) => {
            match identity.guid_type_byte {
                WII_NONE => Some(Family::WiiRemote(WiiAttachment::None)),
                WII_NUNCHUK => Some(Family::WiiRemote(WiiAttachment::Nunchuk)),
                WII_CLASSIC => Some(Family::WiiRemote(WiiAttachment::Classic)),
                WII_U_PRO => Some(Family::ClassicLayout),
                _ => None,
            }
        }
        _ => Some(Family::ClassicLayout),
    }
}

impl Family {
    pub const fn gamecube(self) -> bool {
        matches!(self, Self::GameCube)
    }

    /// The device class preset selection keys on for a player whose channel
    /// carries this family. A Wii channel is dual-analog when a Classic record
    /// arrives on it.
    pub const fn control_device(self) -> ControlDevice {
        let dual_analog = matches!(
            self,
            Self::ClassicLayout | Self::WiiRemote(WiiAttachment::Classic)
        );
        ControlDevice::select(self.gamecube(), dual_analog)
    }
}

/// A connected device's slot in the eight manager channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelTable {
    owners: [Option<u32>; 8],
}

impl ChannelTable {
    /// Assigns the first free channel of the family's bank. A GameCube device
    /// prefers its adapter port (`preferred_port` 0..3) when that channel is
    /// free. Returns `None` when the bank is full; the device then has no
    /// input.
    pub fn assign(
        &mut self,
        device: u32,
        family: Family,
        preferred_port: Option<u8>,
    ) -> Option<u8> {
        if let Some(existing) = self.channel_of(device) {
            return Some(existing);
        }
        let base = if family.gamecube() {
            GAMECUBE_CHANNEL_BASE
        } else {
            0
        };
        let preferred = preferred_port
            .filter(|_| family.gamecube())
            .filter(|&port| port < 4)
            .map(|port| base + port)
            .filter(|&channel| self.owners[channel as usize].is_none());
        let channel = preferred.or_else(|| {
            (base..base + 4).find(|&channel| self.owners[channel as usize].is_none())
        })?;
        self.owners[channel as usize] = Some(device);
        Some(channel)
    }

    pub fn release(&mut self, device: u32) -> Option<u8> {
        let channel = self.channel_of(device)?;
        self.owners[channel as usize] = None;
        Some(channel)
    }

    pub fn channel_of(&self, device: u32) -> Option<u8> {
        self.owners
            .iter()
            .position(|owner| *owner == Some(device))
            .map(|index| index as u8)
    }

    pub fn owner(&self, channel: u8) -> Option<u32> {
        self.owners.get(channel as usize).copied().flatten()
    }
}

/// One channel's record for this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChannelInput {
    Remote(RemoteStatus),
    GameCube(GameCubeStatus),
}

/// A hot-plug change seen while pumping.
#[cfg_attr(
    all(test, not(windows)),
    allow(
        dead_code,
        reason = "Only the Windows SDL backend emits hot-plug events; tests share the frame type."
    )
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotplug {
    Connected {
        channel: u8,
        family: Family,
    },
    /// The device left. Its channel has no sample from now on; the original
    /// reader's skip rule decides what the channel keeps.
    Disconnected {
        channel: u8,
    },
    /// A supported device arrived while its bank was full.
    Unassigned {
        family: Family,
    },
    /// SDL reported a gamepad this host does not map.
    Unsupported,
}

/// Everything the backend produced for one pump.
///
/// This is the seam to gameplay: [`ChannelFrame::apply`] feeds the original
/// channel translation, and host-agnostic action types consume the resulting
/// `ChannelState`s, never SDL state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChannelFrame {
    /// Channels 0..3 carry `Remote`, 4..7 carry `GameCube`; `None` means no
    /// device, which is no input rather than a neutral device.
    pub samples: [Option<ChannelInput>; 8],
    /// The family on each assigned channel.
    pub families: [Option<Family>; 8],
    /// SDL's instance id for each assigned device. A reconnect gets a new one,
    /// even when it reuses the channel within one pump.
    pub instances: [Option<u32>; 8],
    /// The device state each sample was made from, for the host menus.
    pub snapshots: [Option<PadSnapshot>; 8],
    /// Total look drag of a touch controller, in radians, x right and y up.
    /// `None` for a device that looks with a stick or a pointer.
    pub motion: [Option<[f64; 2]>; 8],
    pub hotplug: Vec<Hotplug>,
}

impl ChannelFrame {
    /// Runs the original per-channel reader for all eight channels.
    pub fn apply(
        &self,
        channels: &mut [ChannelState; 8],
        context: RemoteFrameContext,
    ) -> [UpdateOutcome; 8] {
        std::array::from_fn(|index| {
            let channel = &mut channels[index];
            match (index < GAMECUBE_CHANNEL_BASE as usize, self.samples[index]) {
                (true, Some(ChannelInput::Remote(status))) => {
                    channel.update_remote(Some(&status), context)
                }
                (true, _) => channel.update_remote(None, context),
                (false, Some(ChannelInput::GameCube(pad))) => channel.update_gamecube(Some(&pad)),
                (false, _) => channel.update_gamecube(None),
            }
        })
    }

    /// Preset device class for a player using `channel`.
    pub fn control_device(&self, channel: u8) -> Option<ControlDevice> {
        self.families
            .get(channel as usize)
            .copied()
            .flatten()
            .map(Family::control_device)
    }
}

/// Per-device mapping state (edge tracking lives with the device so a
/// disconnect drops it).
pub enum Mapper {
    Classic(Gamepad),
    Remote(wii::Remote),
    GameCube,
}

impl Mapper {
    /// Propagate focus to configurable generic-pad bindings. A neutral raw
    /// snapshot alone is insufficient when a trigger threshold is zero.
    pub fn focus(&mut self, focused: bool) {
        if let Self::Classic(pad) = self {
            pad.focus(focused);
        }
    }

    /// Only generic pads take bindings.
    #[cfg(any(windows, test))]
    pub fn set_bindings(&mut self, bindings: &GamepadBindings) {
        if let Self::Classic(pad) = self {
            pad.set_bindings(bindings);
        }
    }

    pub fn new(family: Family, bindings: &GamepadBindings) -> Self {
        match family {
            Family::ClassicLayout => Self::Classic(Gamepad::new(bindings.clone())),
            Family::WiiRemote(attachment) => Self::Remote(wii::Remote::new(attachment)),
            Family::GameCube => Self::GameCube,
        }
    }

    pub fn sample(&mut self, snapshot: &PadSnapshot) -> ChannelInput {
        match self {
            Self::Classic(pad) => ChannelInput::Remote(pad.sample(snapshot)),
            Self::Remote(remote) => ChannelInput::Remote(remote.sample(snapshot)),
            Self::GameCube => ChannelInput::GameCube(wii::gamecube(snapshot)),
        }
    }
}

#[cfg(test)]
#[path = "tests/devices.rs"]
mod tests;
