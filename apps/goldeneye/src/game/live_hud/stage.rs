//! The mission worker's side of the HUD: it takes the trigger pass's requests,
//! holds the mission while a blocking hint is up and reads the continue press.
//!
//! The original's pause owner and continue input are not reconstructed. Here a
//! blocking hint stops the trigger pass, the player and the camera, and a fresh
//! press of the A or B button continues.
use anyhow::Result;
use ge_core::input::{Buttons, ControlDevice, DEFAULT_AXIS_REMAP};

use super::{Inputs, LiveHud, Player, probe::Event};
use crate::{
    game::{frame::HudFrame, live_triggers::HudRequest, split::MAX_PLAYERS},
    gameplay_input::{
        channel::HostChannel,
        player::{FRAME_CONTEXT, PlayerInput, Source},
    },
};

const CONTINUE: Buttons = Buttons::A.union(Buttons::B);

/// Fresh presses of the device in use.
struct ContinueInput {
    channel: HostChannel,
    source: Option<(Source, Option<u32>)>,
    held: bool,
}

impl ContinueInput {
    fn new() -> Self {
        Self {
            channel: HostChannel::new(DEFAULT_AXIS_REMAP),
            source: None,
            held: false,
        }
    }

    fn frame(&mut self, input: Option<&PlayerInput>) -> bool {
        let source = input.map(|input| (input.source, input.instance));
        if self.source != source {
            self.channel.frame(false, None, FRAME_CONTEXT);
            self.source = source;
            self.held = false;
        }
        let Some(input) = input else {
            return false;
        };
        self.channel
            .frame_device(true, Some(&input.sample), FRAME_CONTEXT);
        // The record's own press edge can fall in a request that ran no frame,
        // so the edge is taken between the frames that did.
        let held = self.channel.state().held[0].intersects(CONTINUE);
        !std::mem::replace(&mut self.held, held) && held
    }
}

pub(in crate::game) struct Stage {
    /// `None` when its assets did not load or it failed; the mission goes on.
    hud: Option<LiveHud>,
    event: Option<Event>,
    frame: Option<HudFrame>,
    continue_inputs: [ContinueInput; MAX_PLAYERS],
}

impl Stage {
    pub fn new(hud: Option<LiveHud>) -> Self {
        Self {
            hud,
            event: None,
            frame: None,
            continue_inputs: std::array::from_fn(|_| ContinueInput::new()),
        }
    }

    /// A paced-out request keeps its event for the next frame that runs.
    pub fn queue(&mut self, event: Option<Event>) {
        self.event = event.or(self.event.take());
    }

    /// The mission waits for the player to continue. Without a HUD nothing
    /// could show the hint, so nothing waits.
    pub fn holds_mission(&self) -> bool {
        self.hud.as_ref().is_some_and(LiveHud::blocking_active)
    }

    /// Hands one trigger pass's requests over, in the order they were issued.
    pub fn request(&mut self, player: Player, device: ControlDevice, requests: &[HudRequest]) {
        self.with(|hud| {
            hud.bind_player(player, device);
            for request in requests {
                match *request {
                    HudRequest::ShowHint(token) => {
                        hud.show_hint(token)?;
                    }
                    HudRequest::HideHint(token) => {
                        hud.hide_hint(token);
                    }
                    HudRequest::Notice(token) => hud.notice(token)?,
                    HudRequest::Count {
                        token,
                        count,
                        total,
                    } => hud.notice_with(token, &format!(" ({count}/{total})"))?,
                }
            }
            Ok(())
        });
    }

    /// Advances the HUD after the player's update.
    pub fn advance(
        &mut self,
        player: Player,
        device: ControlDevice,
        inputs: &[Option<PlayerInput>; MAX_PLAYERS],
        seconds: f32,
    ) {
        let mut continue_requested = false;
        for (state, input) in self.continue_inputs.iter_mut().zip(inputs) {
            continue_requested |= state.frame(input.as_ref());
        }
        if self.hud.is_none() {
            return;
        }
        let event = self.event.take();
        let drawn = self.with(|hud| {
            hud.bind_player(player, device);
            if let Some(event) = event {
                event.apply(hud)?;
            }
            let (_, layers) = hud.advance(Inputs {
                player,
                device,
                continue_requested,
                seconds,
            })?;
            Ok(HudFrame {
                layers,
                evidence: hud.evidence().clone(),
            })
        });
        self.frame = Some(drawn.unwrap_or_default());
    }

    pub fn take_sounds(&mut self) -> Vec<ge_core::hud::notices::SoundEvent> {
        self.hud
            .as_mut()
            .map(LiveHud::take_sounds)
            .unwrap_or_default()
    }

    pub fn take_frame(&mut self) -> Option<HudFrame> {
        self.frame.take()
    }

    /// A HUD fault is reported once and drops the HUD, not the mission.
    fn with<T>(&mut self, body: impl FnOnce(&mut LiveHud) -> Result<T>) -> Option<T> {
        match body(self.hud.as_mut()?) {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("mission HUD stopped: {error:#}");
                self.hud = None;
                // The window keeps the last layers until a frame replaces them.
                self.frame = Some(HudFrame::default());
                None
            }
        }
    }
}
