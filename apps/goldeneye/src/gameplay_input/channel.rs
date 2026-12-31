//! Host lifecycle around one translated controller channel.
//!
//! Native no-sample reads deliberately retain state. Windows focus loss and
//! confirmed device removal instead release the channel. Keep that host policy
//! here, without changing the source translator or inventing a device sample.
use super::devices::ChannelInput;
use ge_core::input::{
    Buttons, ChannelState, PointerSample, RemoteFrameContext, RemoteStatus, UpdateOutcome,
};

pub struct HostChannel {
    state: ChannelState,
    focused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostUpdate {
    Translated(UpdateOutcome),
    ReleasedUnfocused,
    ReleasedDisconnected,
}

impl HostChannel {
    pub fn new(axis_remap: [u8; 4]) -> Self {
        Self {
            state: ChannelState::new(axis_remap),
            focused: true,
        }
    }

    pub fn state(&self) -> &ChannelState {
        &self.state
    }

    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// Call once per simulation input frame. A connected device without a new
    /// sample still takes the native skip path; absence is not disconnection.
    /// Also forward focus changes to the physical mapper to clear held keys.
    pub fn frame(
        &mut self,
        connected: bool,
        sample: Option<&RemoteStatus>,
        context: RemoteFrameContext,
    ) -> HostUpdate {
        if !self.focused {
            self.release();
            return HostUpdate::ReleasedUnfocused;
        }
        if !connected {
            self.release();
            return HostUpdate::ReleasedDisconnected;
        }
        HostUpdate::Translated(self.state.update_remote(sample, context))
    }

    /// [`Self::frame`] for a record of either bank. A GameCube record goes
    /// through the PAD reader, everything else through the Remote reader.
    pub fn frame_device(
        &mut self,
        connected: bool,
        sample: Option<&ChannelInput>,
        context: RemoteFrameContext,
    ) -> HostUpdate {
        match sample {
            Some(ChannelInput::GameCube(pad)) if self.focused && connected => {
                HostUpdate::Translated(self.state.update_gamecube(Some(pad)))
            }
            Some(ChannelInput::Remote(status)) => self.frame(connected, Some(status), context),
            _ => self.frame(connected, None, context),
        }
    }

    fn release(&mut self) {
        self.state.previous = self.state.held;
        self.state.released = self.state.held;
        self.state.held = [Buttons::NONE; 2];
        self.state.pressed = [Buttons::NONE; 2];
        self.state.axes = [0.0; 4];
        self.state.triggers = [0.0; 2];
        self.state.pointer = PointerSample::default();
    }
}

#[cfg(test)]
#[path = "tests/channel.rs"]
mod tests;
