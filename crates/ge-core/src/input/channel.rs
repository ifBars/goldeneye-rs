//! Per-channel state as the input manager keeps it between frames.
use super::{
    Buttons, DeviceType, GameCubeStatus, RemoteExtension, RemoteStatus,
    translate::{
        GAMECUBE_STICK_DIVISOR, GAMECUBE_SUBSTICK_DIVISOR, GAMECUBE_TRIGGER_CLAMP, classic_buttons,
        core_buttons, gamecube_buttons, gamecube_stick_bits, wii_stick_bits,
    },
};
use serde::{Deserialize, Serialize};

/// Channels 0..3 are Wii Remotes; GameCube pad `n` is channel `n + 4`.
pub const GAMECUBE_CHANNEL_BASE: u8 = 4;
/// Axis remap written by the input manager constructor (identity).
pub const DEFAULT_AXIS_REMAP: [u8; 4] = [0, 1, 2, 3];
/// Classic-allowed manager flag as set by KPAD initialisation.
pub const CLASSIC_ALLOWED_DEFAULT: bool = true;
const KPAD_HOME: u32 = 0x8000;
const KPAD_CLASSIC_HOME: u32 = 0x0800;

/// Screen-space pointer, each axis 0..1 with y down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PointerSample {
    pub position: [f32; 2],
    pub valid: bool,
}

/// What a frame did to the channel. `Skipped` leaves every field unchanged,
/// including last frame's pressed/released edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateOutcome {
    /// No connected device or no sample this frame.
    SkippedNoSample,
    /// KPAD reported an error in -7..=-1.
    SkippedReadError(i8),
    Updated {
        /// Core HOME trigger seen while HOME was not suppressed.
        home_requested: bool,
        /// Classic HOME trigger seen. The reader additionally consults an
        /// unresolved predicate before requesting the HOME menu, so this is
        /// reported raw rather than as a request.
        classic_home_triggered: bool,
    },
}

/// Inputs to one Wii channel update that the manager owns rather than the
/// device sample.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteFrameContext {
    /// Manager flag permitting Classic Controller input; when clear a Classic
    /// sample is read as a bare Remote. The manager starts with it set
    /// ([`CLASSIC_ALLOWED_DEFAULT`]); `Default` here is a cleared test value.
    pub classic_allowed: bool,
    /// Manager countdown that suppresses HOME is non-zero.
    pub home_suppressed: bool,
    /// Second button word built by unresolved helpers (likely motion gestures).
    /// Supplied by the caller; zero means none, not "unknown resolved".
    pub auxiliary: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChannelState {
    /// Held words (word 0 buttons, word 1 auxiliary).
    pub held: [Buttons; 2],
    pub previous: [Buttons; 2],
    pub pressed: [Buttons; 2],
    pub released: [Buttons; 2],
    /// Stored axes `[s1x, -s1y, s2x, -s2y]`.
    pub axes: [f32; 4],
    /// GameCube analog L/R after clamp, divided by the clamp.
    pub triggers: [f32; 2],
    pub pointer: PointerSample,
    /// `GetAxis(i)` reads `axes[axis_remap[i]]`. The manager constructor
    /// initialises this to [`DEFAULT_AXIS_REMAP`].
    pub axis_remap: [u8; 4],
}

impl ChannelState {
    pub fn new(axis_remap: [u8; 4]) -> Self {
        Self {
            held: [Buttons::NONE; 2],
            previous: [Buttons::NONE; 2],
            pressed: [Buttons::NONE; 2],
            released: [Buttons::NONE; 2],
            axes: [0.0; 4],
            triggers: [0.0; 2],
            pointer: PointerSample::default(),
            axis_remap,
        }
    }

    /// The manager's `GetAxis`. Out-of-range remap entries return `None`.
    pub fn axis(&self, index: usize) -> Option<f32> {
        let slot = *self.axis_remap.get(index)? as usize;
        self.axes.get(slot).copied()
    }

    fn remapped_axes(&self) -> [f32; 4] {
        // The reader seeds missing axes from GetAxis on the previous values.
        std::array::from_fn(|i| self.axis(i).unwrap_or(0.0))
    }

    /// One Wii Remote frame from the first KPAD sample, or `None` when the
    /// channel is disconnected or KPAD returned no samples.
    pub fn update_remote(
        &mut self,
        sample: Option<&RemoteStatus>,
        context: RemoteFrameContext,
    ) -> UpdateOutcome {
        let Some(status) = sample else {
            return UpdateOutcome::SkippedNoSample;
        };
        if (-7..=-1).contains(&status.error) {
            return UpdateOutcome::SkippedReadError(status.error);
        }
        self.previous = self.held;
        let mut trigger = status.trigger;
        let mut home_requested = false;
        if trigger & KPAD_HOME != 0 {
            if context.home_suppressed {
                trigger &= !KPAD_HOME;
            } else {
                home_requested = true;
            }
        }
        let device = match status.device {
            DeviceType::Classic if !context.classic_allowed => DeviceType::Core,
            DeviceType::Other(0xfb | 0xfc) => DeviceType::Core,
            other => other,
        };
        let mut axes = self.remapped_axes();
        let mut buttons = [Buttons::NONE; 3];
        let mut classic_home_triggered = false;
        self.pointer.valid = false;
        match (device, status.extension) {
            (DeviceType::Core | DeviceType::Nunchuk, extension) => {
                if device == DeviceType::Nunchuk
                    && let RemoteExtension::Nunchuk { stick } = extension
                {
                    axes[0] = stick[0];
                    axes[1] = -stick[1];
                }
                self.pointer = PointerSample {
                    position: status.pointer.map(|p| (1.0 + p) * 0.5),
                    valid: status.pointer_valid != 0,
                };
                buttons = [status.hold, trigger, status.release].map(core_buttons);
            }
            (DeviceType::Classic, RemoteExtension::Classic(classic)) => {
                classic_home_triggered = classic.trigger & KPAD_CLASSIC_HOME != 0;
                axes = [
                    classic.left_stick[0],
                    -classic.left_stick[1],
                    classic.right_stick[0],
                    -classic.right_stick[1],
                ];
                buttons = [classic.hold, classic.trigger, classic.release].map(classic_buttons);
            }
            // A Classic type without a Classic payload, or an unrecognised
            // type: no buttons and no pointer, axes carried.
            _ => {}
        }
        let sticks = wii_stick_bits(axes);
        let previous0 = self.previous[0] & Buttons(0xff00_0ff0);
        let changed = Buttons(sticks.0 ^ previous0.0);
        self.held[0] = sticks | buttons[0];
        self.pressed[0] = (sticks & changed) | buttons[1];
        self.released[0] = (previous0 & changed) | buttons[2];
        let aux = Buttons(context.auxiliary);
        let changed1 = Buttons(aux.0 ^ self.previous[1].0);
        self.held[1] = aux;
        self.pressed[1] = aux & changed1;
        self.released[1] = self.previous[1] & changed1;
        self.axes = axes;
        UpdateOutcome::Updated {
            home_requested,
            classic_home_triggered,
        }
    }

    /// One GameCube pad frame. Only word 0 changes; word 1 is not touched.
    pub fn update_gamecube(&mut self, sample: Option<&GameCubeStatus>) -> UpdateOutcome {
        let Some(pad) = sample else {
            return UpdateOutcome::SkippedNoSample;
        };
        self.previous[0] = self.held[0];
        let held = gamecube_buttons(pad.buttons, pad.triggers)
            | gamecube_stick_bits(pad.stick, pad.substick);
        let changed = Buttons(held.0 ^ self.previous[0].0);
        self.held[0] = held;
        self.pressed[0] = held & changed;
        self.released[0] = self.previous[0] & changed;
        let [sx, sy] = pad.stick.map(f32::from);
        let [cx, cy] = pad.substick.map(f32::from);
        self.axes = [
            sx / GAMECUBE_STICK_DIVISOR,
            -sy / GAMECUBE_STICK_DIVISOR,
            cx / GAMECUBE_SUBSTICK_DIVISOR,
            -cy / GAMECUBE_SUBSTICK_DIVISOR,
        ];
        let clamp = f32::from(GAMECUBE_TRIGGER_CLAMP);
        self.triggers = pad
            .triggers
            .map(|t| f32::from(t.min(GAMECUBE_TRIGGER_CLAMP)) / clamp);
        UpdateOutcome::Updated {
            home_requested: false,
            classic_home_triggered: false,
        }
    }
}
