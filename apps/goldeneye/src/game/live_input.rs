//! The think stage's input half (`801ca8b0`, `80108350`): one device record in,
//! the move and look pairs the locomotion and turn rules read out.
//!
//! A Remote looks with its pointer, whose distance from the screen centre sets
//! a turn rate. A Classic or GameCube record is dual-analog: the look reader's
//! smoothed right stick is the look pair, and neither the pointer filter nor
//! the turn ramp runs.
use anyhow::Result;
use ge_core::input::{
    AutoCentre, Buttons, CommandExtras, ControlDevice, DEFAULT_AXIS_REMAP, Extrapolation,
    LayoutInputs, LookActor, LookInputs, LookOutcome, LookState, LookTuning, MoveInputs,
    PlayerCommand, PointerInputs, PointerOutcome, PointerStage, PointerState, PresetIndices,
    TurnRamp, TurnSettings, command_actions, pointer_turn, read_look_with_pointer, read_move,
    resolve_look_layout, select_preset,
};

use super::presentation::AimPoint;
use crate::gameplay_input::{
    channel::HostChannel,
    player::{FRAME_CONTEXT, PlayerInput, Source},
};

/// Player fields the readers consult.
#[derive(Debug, Clone, Copy)]
pub(super) struct Actor {
    pub aiming: bool,
    /// Byte +0xf58.
    pub look_lock: bool,
    /// Pushing the look stick up looks down.
    pub invert_y: bool,
    /// The ramp the reset stored; used by the first pointer frame.
    pub turn_ramp: TurnRamp,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Frame {
    pub command: PlayerCommand,
    pub cursor: [f32; 2],
    /// The look pair at player +0x518: x right, y up.
    pub look: [f32; 2],
    /// A lost Remote pointer is levelling the view.
    pub auto_centred: bool,
    pub pointer_valid: bool,
    /// Internal buttons down this frame.
    pub held: Buttons,
}

impl Frame {
    /// Where the player aims, which also places the reticle: the middle of the
    /// view for sticks and centred aiming, or else the pointer, if there is one.
    pub fn aim_point(&self, middle: bool) -> Option<AimPoint> {
        if middle {
            Some(AimPoint::Angles([0.; 2]))
        } else {
            self.pointer_valid.then_some(AimPoint::Screen(self.cursor))
        }
    }
}

/// The player's dual-analog flag: a GameCube channel or a Classic record.
pub(super) fn dual_analog(device: ControlDevice) -> bool {
    device != ControlDevice::Remote
}

pub(super) struct LiveInput {
    channel: HostChannel,
    source: Option<(Source, Option<u32>, ControlDevice)>,
    previous_move: [f32; 2],
    /// Player +0x50/+0x54.
    cursor: [f32; 2],
    look: [f32; 2],
    reset_smoothing: bool,
    pointer: PointerState,
    ramp: Option<TurnRamp>,
}

impl LiveInput {
    pub fn new() -> Self {
        Self {
            channel: HostChannel::new(DEFAULT_AXIS_REMAP),
            source: None,
            previous_move: [0.; 2],
            // Host start: the centred cursor with an idle filter.
            cursor: [0.5; 2],
            look: [0.; 2],
            reset_smoothing: false,
            pointer: PointerState {
                pointer: [0.5; 2],
                previous_pointer: [0.5; 2],
                target: [0.5; 2],
                held: [0.5; 2],
                idle: 0.,
                gesture_hold: 0.,
                blend: 0.,
            },
            ramp: None,
        }
    }

    /// `pointer_aim` is the pointer aim option; it is zero on dual-analog play.
    pub fn frame(
        &mut self,
        input: &PlayerInput,
        actor: Actor,
        settings: TurnSettings,
        pointer_aim: u8,
        dt: f32,
    ) -> Result<Frame> {
        let device = input.device;
        let dual = dual_analog(device);
        let source = Some((input.source, input.instance, device));
        if self.source != source {
            // Another physical device must not inherit held input, and a change
            // of the dual-analog flag requests a smoothing reset.
            self.channel.frame(false, None, FRAME_CONTEXT);
            self.reset_smoothing |= self
                .source
                .is_none_or(|(_, _, old)| dual_analog(old) != dual);
            self.source = source;
        }
        self.channel
            .frame_device(true, Some(&input.sample), FRAME_CONTEXT);
        let state = *self.channel.state();
        let axes = std::array::from_fn(|index| state.axis(index).unwrap_or(0.));
        let preset_key = select_preset(device, PresetIndices::PROFILE_DEFAULT, false).key;
        // The fresh profile's layout bytes: move on stick 1, look on stick 2.
        let layout = resolve_look_layout(LayoutInputs {
            restricted: false,
            restricted_row: None,
            dual_analog: dual,
            gamecube_channel: device == ControlDevice::GameCube,
            wii_layout: 0,
            gamecube_layout: 0,
            aim_mode: pointer_aim,
            actor_layout_locked: Some(actor.look_lock),
        });
        let movement = read_move(
            MoveInputs {
                axes,
                held: state.held[0],
                preset_key,
                dual_analog: dual,
                restricted: false,
                aim_mode: pointer_aim,
                layout,
                player_actor_aiming: Some(actor.aiming),
                frame_step: dt,
                time_scale: 1.,
            },
            self.previous_move,
        );
        self.previous_move = movement.smoothed;

        // 801ca8b0: the look reader runs the pointer filter on a Remote.
        let (outcome, filtered) = read_look_with_pointer(
            LookInputs {
                axes,
                held: state.held[0],
                preset_key,
                dual_analog: dual,
                restricted: false,
                aim_mode: pointer_aim,
                layout,
                invert_y: dual && actor.invert_y,
                actor: LookActor::Player {
                    aiming: actor.aiming,
                },
                stick_cursor: !dual,
            },
            LookState {
                look: self.look,
                cursor: Some(self.cursor),
                reset_smoothing: self.reset_smoothing,
            },
            LookTuning {
                frame_step: dt,
                ..LookTuning::RETAINED
            },
            PointerStage {
                state: self.pointer,
                inputs: PointerInputs {
                    sample: state.pointer.valid.then_some(state.pointer.position),
                    smoothing: settings.pointer_smoothing(),
                    frame_step: dt,
                    time_scale: 1.,
                    auto_centre: AutoCentre::PROFILE_DEFAULT,
                    // Consulted only with auto-centre off.
                    extrapolation: Extrapolation::Unavailable,
                },
            },
        );
        let LookOutcome::Frame(frame) = outcome else {
            anyhow::bail!("player look reader did not return a frame");
        };
        self.look = frame.state.look;
        self.reset_smoothing = frame.state.reset_smoothing;
        let command = PlayerCommand::build(
            movement,
            outcome,
            command_actions(&Default::default()),
            CommandExtras::default(),
        );

        let (look, auto_centred) = if dual {
            self.cursor = frame.state.cursor.unwrap_or(self.cursor);
            // 80108350 copies command +0x20; the command cursor is not a
            // screen position, so virtual +0x1b8 has nothing to turn by.
            (command.look, false)
        } else {
            let Some(PointerOutcome::Frame(filtered)) = filtered else {
                anyhow::bail!("player pointer filter did not return a frame");
            };
            self.pointer = filtered.state;
            self.cursor = filtered.cursor;
            // 80108350: on the pointer path the cursor becomes the look pair
            // through virtual +0x1b8. The fresh profile enables the pointer.
            let ramp = self.ramp.get_or_insert(actor.turn_ramp);
            (
                pointer_turn(filtered.cursor, settings, true, ramp, dt),
                filtered.auto_centred,
            )
        };
        Ok(Frame {
            command,
            cursor: self.cursor,
            look,
            auto_centred,
            pointer_valid: !dual && state.pointer.valid,
            held: state.held[0],
        })
    }
}

/// Finds fresh presses between the frames that ran.
#[derive(Default)]
pub(super) struct Presses {
    /// The device and its buttons down in the last frame. `None` after a pause:
    /// whatever is down then was pressed for something else.
    previous: Option<(ControlDevice, Buttons)>,
}

impl Presses {
    pub fn pressed(&self, held: Option<(ControlDevice, Buttons)>, button: Buttons) -> bool {
        let (Some((device, held)), Some((last, before))) = (held, self.previous) else {
            return false;
        };
        // One device's buttons say nothing about another's.
        held.contains(button) && !(device == last && before.contains(button))
    }

    pub fn end_frame(&mut self, held: Option<(ControlDevice, Buttons)>) {
        self.previous = held;
    }
}

#[cfg(test)]
#[path = "tests/live_input.rs"]
mod tests;
