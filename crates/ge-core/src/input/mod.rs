//! Controller input rules for in-mission play.
//!
//! The Wii input manager reads up to four Wii Remotes (KPAD channels 0..3) and
//! four GameCube pads (channels 4..7) once per frame. Each read is translated
//! into one internal button word, edge words and four stick axes. This module
//! reproduces that translation from device-shaped records supplied by the host.
//!
//! Only translation rules with static evidence are implemented. The mapping of
//! internal buttons to gameplay actions (fire, aim, crouch, reload, …), turn-box
//! dead zones and the pointer cursor filter are not resolved here; callers must
//! not treat their absence as a default.
mod buttons;
mod channel;
mod devices;
mod look;
mod remap;
mod translate;

pub use buttons::Buttons;
pub use channel::{
    ChannelState, GAMECUBE_CHANNEL_BASE, PointerSample, RemoteFrameContext, UpdateOutcome,
};
pub use devices::{ClassicStatus, DeviceType, GameCubeStatus, RemoteExtension, RemoteStatus};
pub use look::{LookLayout, StickPair, select_look};
pub use remap::{DEFAULT_REMAP, REMAP_CANDIDATES, REMAP_SLOTS, resolve_remap};
pub use translate::{
    GAMECUBE_STICK_DIVISOR, GAMECUBE_SUBSTICK_DIVISOR, GAMECUBE_TRIGGER_CLAMP,
    GAMECUBE_TRIGGER_DIGITAL, classic_buttons, core_buttons, gamecube_buttons,
};

#[cfg(test)]
mod tests;
