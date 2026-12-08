//! Per-frame move vector for one player (`801c8940`).
//!
//! The move reader is the look reader's counterpart: it takes the stick the
//! look layout leaves over, applies a dead zone on dual-analog play and
//! smooths the result. It writes the command's raw move pair (`+0x08`) and
//! smoothed move pair (`+0x10`), which the actor intake turns into the move
//! direction and strength (`movement::stick`).
use super::{
    Buttons, LookLayout, StickPair, bindings::GAMECUBE_R_MODIFIER_PRESET, look_frame::dead_zone,
};
use serde::{Deserialize, Serialize};

/// Move dead zone `(inner, outer)` (`806e95a8`, `806e95ac`).
pub const MOVE_DEAD_ZONE: [f32; 2] = [f32::from_bits(0x3e19_999a), 1.0];
/// Smoothing base (a double constant, `806efe70`).
pub const MOVE_SMOOTHING_BASE: f64 = 0.25;
/// Fixed factor in the smoothing exponent (`806efe78`).
pub const MOVE_SMOOTHING_EXPONENT_FACTOR: f32 = 10.0;

/// Inputs for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoveInputs {
    /// `GetAxis(0..=3)` for the player's channel.
    pub axes: [f32; 4],
    /// Held word 0 for the channel, for the R-modifier gate.
    pub held: Buttons,
    pub preset_key: u32,
    pub dual_analog: bool,
    /// Restricted-mode predicate; owner unresolved, caller supplies it.
    pub restricted: bool,
    /// Raw pointer aim-mode byte (player `+0x137`).
    pub aim_mode: u8,
    /// From `resolve_look_layout`.
    pub layout: LookLayout,
    /// `None` when the actor slot does not hold the player actor class;
    /// otherwise whether either aim byte (`+0xd00`, `+0x5e4`) is set.
    pub player_actor_aiming: Option<bool>,
    /// Frame step (`806e9e50`) and time scale (`806e9e64`).
    pub frame_step: f32,
    pub time_scale: f32,
}

/// Outputs for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoveFrame {
    /// Command `+0x08`: the move vector before smoothing.
    pub raw: [f32; 2],
    /// Command `+0x10` and player `+0x40/+0x44`: the smoothed move vector.
    pub smoothed: [f32; 2],
}

/// The move pair for a layout. Layout 0 moves with stick 1 and layout 1 with
/// stick 2; layouts 2 and 3 split the axes the opposite way from look.
pub fn select_move(layout: LookLayout, sticks: StickPair) -> [f32; 2] {
    let StickPair { first, second } = sticks;
    match layout {
        LookLayout::SecondStick => first,
        LookLayout::FirstStick => second,
        LookLayout::FirstXSecondY => [second[0], first[1]],
        LookLayout::SecondXFirstY => [first[0], second[1]],
    }
}

/// The smoothing factor `0.25^(10 * frame_step * time_scale)`. Uses the host
/// `powf`; bit parity with the original routine is unverified.
pub fn move_smoothing_factor(frame_step: f32, time_scale: f32) -> f32 {
    let exponent = MOVE_SMOOTHING_EXPONENT_FACTOR * (frame_step * time_scale);
    MOVE_SMOOTHING_BASE.powf(f64::from(exponent)) as f32
}

/// Runs the reader. `previous` is the player's smoothed move (`+0x40/+0x44`).
pub fn read_move(inputs: MoveInputs, previous: [f32; 2]) -> MoveFrame {
    let sticks = StickPair::from_axes(inputs.axes);
    let first = sticks.first;
    let mut second = sticks.second;
    if inputs.preset_key == GAMECUBE_R_MODIFIER_PRESET && inputs.held.contains(Buttons::R) {
        second = [0.0; 2];
    }
    if !inputs.dual_analog {
        second = [0.0; 2];
    }
    let mut movement = select_move(inputs.layout, StickPair { first, second });
    let pointer_aim_mode = !inputs.restricted && !inputs.dual_analog && inputs.aim_mode == 2;
    if pointer_aim_mode && inputs.player_actor_aiming == Some(true) {
        movement = [0.0; 2];
    }
    if inputs.dual_analog && inputs.player_actor_aiming.is_some() {
        let [inner, outer] = MOVE_DEAD_ZONE;
        movement = movement.map(|v| dead_zone(v, inner, outer));
    }
    let k = move_smoothing_factor(inputs.frame_step, inputs.time_scale);
    let smoothed = [
        movement[0] + (previous[0] - movement[0]) * k,
        movement[1] + (previous[1] - movement[1]) * k,
    ];
    MoveFrame {
        raw: movement,
        smoothed,
    }
}
