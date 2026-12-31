//! Controller input rules for in-mission play.
//!
//! The Wii input manager reads up to four Wii Remotes (KPAD channels 0..3) and
//! four GameCube pads (channels 4..7) once per frame. Each read is translated
//! into one internal button word, edge words and four stick axes. This module
//! reproduces that translation from device-shaped records supplied by the host.
//!
//! Control presets map internal buttons to player action bits; the move and
//! look readers turn stick axes (and, on the Wii Remote, the pointer filter)
//! into the command's stick pairs; `command` assembles the per-frame player
//! command the actor intake consumes. Action identities carry evidence
//! grades, and the turn settings, aim-assist and yaw-rate rules feed the
//! actor turn update (see `docs/player-actions.md` and
//! `docs/player-command.md`). None of this is wired into live play.
mod actions;
mod aim_assist;
mod bindings;
mod buttons;
mod channel;
mod command;
mod devices;
mod free_aim;
mod identity;
mod look;
mod look_frame;
mod move_stick;
mod pointer;
mod pointer_turn;
mod presets;
mod remap;
mod translate;
mod turn;
mod turn_settings;

pub use actions::{
    ACTION_MERGE_SOURCES, ACTION_MERGED, ACTION_PENDING_HELPER, ActionBits, ActionContext,
    ChannelEdges, CommandActions, MappedActions, NORMAL_SLOTS, RESTRICTED_SLOTS, TILT_THRESHOLD,
    command_actions, map_actions,
};
pub use aim_assist::{
    AIMED_RATE_FACTOR, ASSIST_FAR, ASSIST_FAR_DEGREES, ASSIST_NEAR, ASSIST_NEAR_DEGREES,
    AssistInputs, AssistResult, DEGREES_TO_RADIANS, DIRECTION_EPSILON, OPPOSITION_EPSILON,
    UNAIMED_RATE_FACTOR, WEIGHT_APPROACH_RATE, YawStep, approach, assist, yaw_step,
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
pub use command::{CommandExtras, CommandField, PlayerCommand};
pub use devices::{ClassicStatus, DeviceType, GameCubeStatus, RemoteExtension, RemoteStatus};
pub use free_aim::{AimStep, FreeAim, free_aim};
pub use identity::{
    ACTION_IDENTITIES, ActionIdentity, ActionState, ActionTrigger, ControlLayout, Evidence,
    GameplayAction, PhysicalButton, SlotBinding, action_bindings, action_identity, slot_bindings,
};
pub use look::{LookLayout, StickPair, select_look};
pub use look_frame::{
    CURSOR_CENTRE, LayoutInputs, LookActor, LookFrame, LookInputs, LookOutcome, LookState,
    LookTuning, PointerStage, SMOOTHING_BASE, SMOOTHING_EXPONENT_FACTOR, STICK_CURSOR_STEP,
    dead_zone, read_look, read_look_with_pointer, resolve_look_layout, smoothing_factor,
};
pub use move_stick::{
    MOVE_DEAD_ZONE, MOVE_SMOOTHING_BASE, MOVE_SMOOTHING_EXPONENT_FACTOR, MoveFrame, MoveInputs,
    move_smoothing_factor, read_move, select_move,
};
pub use pointer::{
    AutoCentre, Extrapolation, GESTURE_BLEND_SECONDS, GESTURE_EASE_EXPONENT, POINTER_CENTRE,
    PointerFrame, PointerInputs, PointerOutcome, PointerState, RECENTRE_BLEND_SECONDS,
    RECENTRE_EASE_EXPONENT, RETURN_BLEND_SECONDS, RETURN_EASE_EXPONENT, filter_pointer,
    pointer_frame_step,
};
pub use pointer_turn::{AUTO_LEVEL_DELAY, TurnRamp, auto_level, pointer_turn, response_curve};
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
pub use turn_settings::{
    POINTER_OVERRIDE_FIELD3, PROFILE_DEFAULT_SETTINGS_BYTE, PlayerTurnSets, ProfileControlFloats,
    TURN_RATE_SCALE_X, TURN_RATE_SCALE_Y, TurnSettings, TurnSettingsInputs, TurnSettingsPending,
    ZoomScale, turn_rate, turn_settings,
};

#[cfg(test)]
mod tests;
