//! Controller input rules for in-mission play.
//!
//! The Wii input manager reads up to four Wii Remotes (KPAD channels 0..3) and
//! four GameCube pads (channels 4..7) once per frame. Each read is translated
//! into one internal button word, edge words and four stick axes. This module
//! reproduces that translation from device-shaped records supplied by the host.
//!
//! Control presets map internal buttons to player action bits, and the look
//! reader turns stick axes into the command look vector (see
//! `docs/player-actions.md`). Gameplay names for action bits, the Wii Remote
//! pointer filter and the yaw rate helper are not resolved; callers must not
//! treat their absence as a default. None of this is wired into live play.
mod actions;
mod bindings;
mod buttons;
mod channel;
mod devices;
mod look;
mod look_frame;
mod presets;
mod remap;
mod translate;
mod turn;

pub use actions::{
    ACTION_MERGE_SOURCES, ACTION_MERGED, ACTION_PENDING_HELPER, ActionBits, ActionContext,
    ChannelEdges, CommandActions, MappedActions, NORMAL_SLOTS, RESTRICTED_SLOTS, TILT_THRESHOLD,
    command_actions, map_actions,
};
pub use bindings::{
    Binding, BindingTable, ButtonBinding, GAMECUBE_R_MODIFIER_PRESET, GESTURE_MASK_HIGH,
    GESTURE_MASK_LOW, Gesture, HASH_GESTURE_FIRST, HASH_GESTURE_SECOND, HASH_TILT, resolve_binding,
};
pub use buttons::Buttons;
pub use channel::{
    CLASSIC_ALLOWED_DEFAULT, ChannelState, DEFAULT_AXIS_REMAP, GAMECUBE_CHANNEL_BASE,
    PointerSample, RemoteFrameContext, UpdateOutcome,
};
pub use devices::{ClassicStatus, DeviceType, GameCubeStatus, RemoteExtension, RemoteStatus};
pub use look::{LookLayout, StickPair, select_look};
pub use look_frame::{
    CURSOR_CENTRE, LayoutInputs, LookActor, LookFrame, LookInputs, LookOutcome, LookState,
    LookTuning, SMOOTHING_BASE, SMOOTHING_EXPONENT_FACTOR, STICK_CURSOR_STEP, dead_zone, read_look,
    resolve_look_layout, smoothing_factor,
};
pub use presets::{
    ControlDevice, PRESET_KEY_BASE, PRESET_ROW_BYTES, PRESET_ROW_WORDS, PresetIndices, PresetRow,
    PresetSelection, PresetTable, select_preset,
};
pub use remap::{DEFAULT_REMAP, REMAP_CANDIDATES, REMAP_SLOTS, resolve_remap};
pub use translate::{
    GAMECUBE_STICK_DIVISOR, GAMECUBE_SUBSTICK_DIVISOR, GAMECUBE_TRIGGER_CLAMP,
    GAMECUBE_TRIGGER_DIGITAL, classic_buttons, core_buttons, gamecube_buttons,
};
pub use turn::{
    ALTERNATE_RATE_SCALE, LOOK_GAIN, PitchStep, TWO_PI_F64, step_pitch, wrap_pitch, yaw_input,
};

#[cfg(test)]
mod tests;
