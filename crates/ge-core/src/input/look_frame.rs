//! Per-frame look vector and cursor for one player, from channel axes.
//!
//! This is the player look reader. On the pointer path it calls the Wii
//! Remote pointer filter (`pointer`) when the caller supplies its inputs;
//! otherwise those outputs are reported as pending (`None`).
use super::{
    Buttons, LookLayout, StickPair,
    bindings::GAMECUBE_R_MODIFIER_PRESET,
    pointer::{PointerInputs, PointerOutcome, PointerState, filter_pointer},
    presets::PresetRow,
    select_look,
};
use serde::{Deserialize, Serialize};

/// Retained tuning values. They live in writable small-data, so a later
/// writer is possible; none has been found.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LookTuning {
    /// Per-axis dead zone `(inner, outer)`.
    pub dead_zone: [f32; 2],
    /// Frame step in seconds.
    pub frame_step: f32,
    /// Time scale multiplied into the frame step.
    pub time_scale: f32,
    /// Smoothing rate multiplied into the exponent.
    pub smoothing_rate: f32,
}

impl LookTuning {
    /// Values as initialised in the SJBE52 r0 image.
    pub const RETAINED: Self = Self {
        dead_zone: [f32::from_bits(0x3df5_c28f), 1.0],
        frame_step: f32::from_bits(0x3c88_8889),
        time_scale: 1.0,
        smoothing_rate: 4.5,
    };
}

/// Smoothing base raised to the exponent (a double constant).
pub const SMOOTHING_BASE: f64 = 0.5;
/// Fixed factor in the smoothing exponent.
pub const SMOOTHING_EXPONENT_FACTOR: f32 = 10.0;
/// Cursor step per frame per unit of stick 2 when the stick drives the cursor.
pub const STICK_CURSOR_STEP: f32 = 0.1;
/// Cursor centre written when the cursor is reset.
pub const CURSOR_CENTRE: f32 = 0.5;

/// What the player's actor slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LookActor {
    /// No actor: the reader returns zeroed outputs and leaves state alone.
    Absent,
    /// An actor that is not the player actor class. The dead zone and aim
    /// override are skipped.
    Other,
    /// The player actor. `aiming` is either of its two aim bytes.
    Player { aiming: bool },
}

/// Player fields the reader keeps between frames.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LookState {
    /// Smoothed look vector.
    pub look: [f32; 2],
    /// Cursor position. `None` after the pointer filter would have written it.
    pub cursor: Option<[f32; 2]>,
    /// Smoothing reset request, set when the dual-analog flag changes.
    pub reset_smoothing: bool,
}

/// Inputs for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LookInputs {
    /// `GetAxis(0..=3)` for the player's channel.
    pub axes: [f32; 4],
    /// Held word 0 for the channel.
    pub held: Buttons,
    pub preset_key: u32,
    pub dual_analog: bool,
    /// Restricted-mode predicate; owner unresolved, caller supplies it.
    pub restricted: bool,
    /// Raw pointer aim-mode byte; only value 2 has an effect here.
    pub aim_mode: u8,
    /// From [`resolve_look_layout`].
    pub layout: LookLayout,
    /// Profile invert-Y byte is non-zero.
    pub invert_y: bool,
    pub actor: LookActor,
    /// View byte choosing stick-driven cursor movement. The command builder
    /// writes it as `!dual_analog` immediately before this reader runs.
    pub stick_cursor: bool,
}

/// Outputs for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LookFrame {
    /// Look vector stored in the command (x right, y up, each about -1..1).
    pub look: [f32; 2],
    /// Command cursor. When `cursor_is_position` is false it carries the
    /// unsmoothed look vector instead of a screen position. `None` means the
    /// unmodelled pointer filter supplies it.
    pub cursor: Option<[f32; 2]>,
    /// Command byte `+0x30`. `None` means the pointer filter supplies it.
    pub cursor_active: Option<bool>,
    /// Command byte `+0x31`.
    pub cursor_is_position: bool,
    /// Command byte `+0x32`. `None` means the pointer filter supplies it.
    pub pointer_byte: Option<bool>,
    pub state: LookState,
}

/// The reader result.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LookOutcome {
    /// No actor: command look and cursor are zero, bytes are zero and the
    /// player state is unchanged (including the smoothing reset request).
    NoActor,
    Frame(LookFrame),
}

/// Inputs to the layout resolver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutInputs<'a> {
    pub restricted: bool,
    /// The selected preset row, if the table has it (restricted mode only).
    pub restricted_row: Option<&'a PresetRow>,
    pub dual_analog: bool,
    pub gamecube_channel: bool,
    /// Wii and GameCube layout bytes from the profile.
    pub wii_layout: u8,
    pub gamecube_layout: u8,
    pub aim_mode: u8,
    /// `None` when the actor slot is not the player actor; otherwise whether
    /// the actor's layout-lock byte is set.
    pub actor_layout_locked: Option<bool>,
}

/// Look layout selection.
pub fn resolve_look_layout(inputs: LayoutInputs<'_>) -> LookLayout {
    if inputs.restricted {
        let raw = inputs
            .restricted_row
            .map_or(0, PresetRow::restricted_layout);
        return LookLayout::from_raw(raw);
    }
    if inputs.dual_analog {
        let raw = if inputs.gamecube_channel {
            inputs.gamecube_layout
        } else {
            inputs.wii_layout
        };
        return LookLayout::from_raw(raw);
    }
    if inputs.aim_mode == 2 && inputs.actor_layout_locked == Some(false) {
        LookLayout::FirstXSecondY
    } else {
        LookLayout::SecondStick
    }
}

/// One-axis dead zone: clamp `|v|` into `[inner, outer]`, rescale to 0..1 and
/// restore the sign (zero counts as positive). Equal bounds yield `±inner`.
pub fn dead_zone(value: f32, inner: f32, outer: f32) -> f32 {
    let magnitude = if inner == outer {
        inner
    } else {
        let a = value.abs();
        let clamped = if a >= outer {
            outer
        } else if a <= inner {
            inner
        } else {
            a
        };
        // The original also multiplies by 1.0 and adds 0.0; neither changes a
        // non-negative quotient.
        (clamped - inner) / (outer - inner)
    };
    if value >= 0.0 { magnitude } else { -magnitude }
}

fn clamp_unit(value: f32) -> f32 {
    // Upper test first, then lower; NaN passes through either way.
    value.clamp(0.0, 1.0)
}

/// The smoothing factor `0.5^(10 * frame_step * time_scale * rate)`. Uses the
/// host `powf`; bit parity with the original routine is unverified.
pub fn smoothing_factor(tuning: LookTuning) -> f32 {
    let exponent =
        SMOOTHING_EXPONENT_FACTOR * (tuning.frame_step * tuning.time_scale) * tuning.smoothing_rate;
    SMOOTHING_BASE.powf(f64::from(exponent)) as f32
}

/// Runs the reader for one frame. On the pointer path the filter is not run
/// and its outputs are reported pending; see [`read_look_with_pointer`].
pub fn read_look(inputs: LookInputs, state: LookState, tuning: LookTuning) -> LookOutcome {
    read_look_inner(inputs, state, tuning, None).0
}

/// Pointer filter inputs for [`read_look_with_pointer`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointerStage {
    pub state: PointerState,
    pub inputs: PointerInputs,
}

/// Runs the reader with the pointer filter (`801c9a90`) on the pointer path.
/// The filter needs the player's current cursor; when `state.cursor` is
/// `None` the filter is not run and its outputs stay pending. The second
/// value is the filter result when it ran.
pub fn read_look_with_pointer(
    inputs: LookInputs,
    state: LookState,
    tuning: LookTuning,
    pointer: PointerStage,
) -> (LookOutcome, Option<PointerOutcome>) {
    read_look_inner(inputs, state, tuning, Some(pointer))
}

fn read_look_inner(
    inputs: LookInputs,
    state: LookState,
    tuning: LookTuning,
    pointer: Option<PointerStage>,
) -> (LookOutcome, Option<PointerOutcome>) {
    let aiming = match inputs.actor {
        LookActor::Absent => return (LookOutcome::NoActor, None),
        LookActor::Other => None,
        LookActor::Player { aiming } => Some(aiming),
    };
    let sticks = StickPair::from_axes(inputs.axes);
    let first = sticks.first;
    let mut second = sticks.second;
    if inputs.preset_key == GAMECUBE_R_MODIFIER_PRESET && inputs.held.contains(Buttons::R) {
        second = [0.0; 2];
    }
    let mut second_raw = second;
    if !inputs.dual_analog {
        second = [0.0; 2];
    }
    let mut look = select_look(inputs.layout, StickPair { first, second });
    let pointer_aim_mode = !inputs.restricted && !inputs.dual_analog && inputs.aim_mode == 2;
    if pointer_aim_mode && aiming == Some(true) {
        look = first;
    }
    if inputs.invert_y {
        look[1] = -look[1];
    }
    if aiming.is_some() {
        let [inner, outer] = tuning.dead_zone;
        look = look.map(|v| dead_zone(v, inner, outer));
        second_raw = second_raw.map(|v| dead_zone(v, inner, outer));
    }

    let mut next = state;
    let mut cursor;
    let mut cursor_active;
    let cursor_is_position;
    let mut pointer_byte;
    let mut pointer_outcome = None;
    if !inputs.dual_analog {
        // The pointer filter writes the cursor and two command bytes.
        next.cursor = None;
        cursor = None;
        cursor_active = None;
        pointer_byte = None;
        cursor_is_position = true;
        if let (Some(stage), Some(current)) = (pointer, state.cursor) {
            let outcome = filter_pointer(current, stage.state, stage.inputs);
            match outcome {
                PointerOutcome::Frame(frame) => {
                    next.cursor = Some(frame.cursor);
                    cursor = next.cursor;
                    cursor_active = Some(frame.valid);
                    pointer_byte = Some(frame.auto_centred);
                }
                PointerOutcome::Pending { auto_centred, .. } => {
                    pointer_byte = Some(auto_centred);
                }
            }
            pointer_outcome = Some(outcome);
        }
    } else if inputs.stick_cursor {
        let position = state.cursor.map(|[x, y]| {
            [
                clamp_unit(x + STICK_CURSOR_STEP * second_raw[0]),
                clamp_unit(y + STICK_CURSOR_STEP * -second_raw[1]),
            ]
        });
        next.cursor = position;
        cursor = position;
        cursor_active = Some(true);
        pointer_byte = Some(false);
        cursor_is_position = true;
    } else {
        next.cursor = Some([CURSOR_CENTRE; 2]);
        cursor = Some(look);
        cursor_active = Some(true);
        pointer_byte = Some(false);
        cursor_is_position = false;
    }
    if cursor_is_position && pointer_aim_mode {
        cursor_active = Some(false);
        next.cursor = Some([CURSOR_CENTRE; 2]);
        cursor = next.cursor;
    }

    let smooth = inputs.dual_analog
        && cursor_active == Some(true)
        && !cursor_is_position
        && !state.reset_smoothing;
    next.look = if smooth {
        let k = smoothing_factor(tuning);
        [
            look[0] + (state.look[0] - look[0]) * k,
            look[1] + (state.look[1] - look[1]) * k,
        ]
    } else {
        look
    };
    next.reset_smoothing = false;
    let frame = LookOutcome::Frame(LookFrame {
        look: next.look,
        cursor,
        cursor_active,
        cursor_is_position,
        pointer_byte,
        state: next,
    });
    (frame, pointer_outcome)
}
