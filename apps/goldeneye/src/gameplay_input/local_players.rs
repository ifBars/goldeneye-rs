//! Which device drives each local player, and how each of them aims.
//!
//! Host policy, not reconstructed behaviour. One player follows the last
//! device used. With two players a device belongs to one of them and stays
//! there until it is unplugged.
use super::{
    aim::{AimInput, AimStyle, RADIANS_PER_COUNT, StickSettings},
    devices::ChannelFrame,
    keyboard::Activity,
    player::{ActiveDevice, PadPresses, PlayerInput, Source},
};
use ge_core::input::{ControlDevice, RemoteStatus};

pub const MAX_LOCAL_PLAYERS: usize = 2;

/// Everything one player supplies for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalInput {
    pub input: PlayerInput,
    pub aim: AimInput,
}

/// A player's part of the window: x, y, width and height as fractions.
pub type ViewArea = [f32; 4];
pub const FULL_VIEW: ViewArea = [0., 0., 1., 1.];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Holder {
    source: Source,
    instance: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
struct Player {
    /// Used with two players.
    holder: Option<Holder>,
    /// The pad that last left this player. If it returns as the same device,
    /// the player gets it back.
    last_pad: Option<u32>,
    aim: AimInput,
    sensitivity: f64,
}

pub struct LocalPlayers {
    count: usize,
    players: [Player; MAX_LOCAL_PLAYERS],
    /// The single player's device.
    active: ActiveDevice,
    presses: PadPresses,
    /// Mouse total already shared out.
    counts: Option<[f64; 2]>,
    /// The keyboard was used since the devices were handed out, so a phone may
    /// no longer take its player without a press.
    keyboard_used: bool,
    /// Each touch controller's drag total already added to its player.
    drags: [Option<(u32, [f64; 2])>; 8],
}

const KEYBOARD: Holder = Holder {
    source: Source::KeyboardMouse,
    instance: None,
};

impl LocalPlayers {
    /// `count` is 1 or 2. Both players start with the same aim mode, style and
    /// sensitivity.
    pub fn new(count: usize, mode: u8, style: AimStyle, sensitivity: f64) -> Self {
        let player = |holder| Player {
            holder,
            last_pad: None,
            aim: AimInput {
                mode,
                style,
                ..AimInput::default()
            },
            sensitivity,
        };
        Self {
            count: count.clamp(1, MAX_LOCAL_PLAYERS),
            players: [player(Some(KEYBOARD)), player(None)],
            active: ActiveDevice::default(),
            presses: PadPresses::default(),
            counts: None,
            keyboard_used: false,
            drags: [None; 8],
        }
    }

    /// Changing the number of players hands the devices out again.
    pub fn set_count(&mut self, count: usize) {
        let count = count.clamp(1, MAX_LOCAL_PLAYERS);
        if count != self.count {
            self.count = count;
            self.players[0].holder = Some(KEYBOARD);
            self.players[1].holder = None;
            self.keyboard_used = false;
            for player in &mut self.players {
                player.last_pad = None;
            }
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn style(&self, player: usize) -> AimStyle {
        self.players[player].aim.style
    }

    pub fn set_style(&mut self, player: usize, style: AimStyle) {
        self.players[player].aim.style = style;
    }

    #[expect(dead_code, reason = "Saved profiles will set it.")]
    pub fn set_stick(&mut self, player: usize, stick: StickSettings) {
        self.players[player].aim.stick = stick;
    }

    pub fn sensitivity(&self, player: usize) -> f64 {
        self.players[player].sensitivity
    }

    /// Scales mouse motion; 1 is the ordinary speed.
    pub fn set_mouse_speed(&mut self, player: usize, speed: f64) {
        self.players[player].sensitivity = speed;
    }

    /// The device a player uses; `None` without one.
    pub fn source(&self, player: usize) -> Option<Source> {
        if self.count == 1 {
            return (player == 0).then(|| self.active.source());
        }
        self.players[player].holder.map(|holder| holder.source)
    }

    /// Call once per gamepad pump, with the keyboard and mouse activity since
    /// the previous call.
    pub fn update(&mut self, pads: &ChannelFrame, keyboard: Activity) {
        // Both trackers run, so a change of player count sees no stale press.
        self.active.update(pads, keyboard);
        let pressed = self.presses.update(pads);
        if self.count == 1 {
            return;
        }
        for player in &mut self.players {
            if let Some(Holder {
                source: Source::Pad(channel),
                instance,
            }) = player.holder
                && (pads.samples[channel as usize].is_none()
                    || pads.instances[channel as usize] != instance)
            {
                player.holder = None;
                player.last_pad = instance;
            }
        }
        self.keyboard_used |= keyboard == Activity::Press;
        for (channel, used) in pressed.into_iter().enumerate() {
            // Typing the join code already asked to play, so a phone needs no
            // press and sees its view as soon as a match starts.
            let joined = pads.motion[channel].is_some();
            if !used && !joined {
                continue;
            }
            let pad = Holder {
                source: Source::Pad(channel as u8),
                instance: pads.instances[channel],
            };
            if self.held(pad) {
                continue;
            }
            // Its old player, then a free one; otherwise the keyboard gives way.
            let find = |test: &dyn Fn(&Player) -> bool| self.players.iter().position(test);
            let free = |player: &Player| player.holder.is_none();
            let slot = find(&|player| {
                free(player) && pad.instance.is_some() && player.last_pad == pad.instance
            })
            .or_else(|| find(&free))
            .or_else(|| {
                find(&|player| player.holder == Some(KEYBOARD) && (used || !self.keyboard_used))
            });
            if let Some(slot) = slot {
                self.players[slot].holder = Some(pad);
            }
        }
        if keyboard == Activity::Press
            && !self.held(KEYBOARD)
            && let Some(free) = self
                .players
                .iter_mut()
                .find(|player| player.holder.is_none())
        {
            free.holder = Some(KEYBOARD);
        }
    }

    /// Which player's view each phone shows: its own player's. With one player
    /// a phone shows that view before it takes over the controls.
    pub fn phone_views(&self, pads: &ChannelFrame) -> Vec<(u32, usize)> {
        (0..8u8)
            .filter(|&channel| pads.motion[channel as usize].is_some())
            .filter_map(|channel| {
                let player = match self.count {
                    1 => 0,
                    _ => self.players.iter().position(|player| {
                        player
                            .holder
                            .is_some_and(|holder| holder.source == Source::Pad(channel))
                    })?,
                };
                Some((pads.instances[channel as usize]?, player))
            })
            .collect()
    }

    fn held(&self, holder: Holder) -> bool {
        self.players
            .iter()
            .any(|player| player.holder == Some(holder))
    }

    /// The player the mouse aims for: the one on the keyboard, or else the
    /// first Wii Remote, which has no pointer of its own in SDL.
    pub fn mouse_player(&self, pads: &ChannelFrame) -> Option<usize> {
        let remote = |source| match source {
            Source::KeyboardMouse => false,
            Source::Pad(channel) => pads.control_device(channel) == Some(ControlDevice::Remote),
        };
        if self.count == 1 {
            let source = self.active.source();
            return (source == Source::KeyboardMouse || remote(source)).then_some(0);
        }
        let find = |test: &dyn Fn(Source) -> bool| {
            self.players
                .iter()
                .position(|player| player.holder.is_some_and(|holder| test(holder.source)))
        };
        find(&|source| source == Source::KeyboardMouse).or_else(|| find(&remote))
    }

    /// How far each touch controller was dragged since the last call.
    fn take_drags(&mut self, pads: &ChannelFrame) -> [Option<[f64; 2]>; 8] {
        std::array::from_fn(|channel| {
            let now = pads.instances[channel].zip(pads.motion[channel]);
            let last = std::mem::replace(&mut self.drags[channel], now);
            let (instance, total) = now?;
            Some(match last {
                Some((same, last)) if same == instance => {
                    std::array::from_fn(|axis| total[axis] - last[axis])
                }
                _ => [0.; 2],
            })
        })
    }

    /// One frame of input for each player. `None` means the player has no
    /// device. `counts` is the running mouse total, y down, and `views` places
    /// each player in the window.
    pub fn inputs(
        &mut self,
        pads: &ChannelFrame,
        keyboard: RemoteStatus,
        counts: [f64; 2],
        views: [ViewArea; MAX_LOCAL_PLAYERS],
    ) -> [Option<LocalInput>; MAX_LOCAL_PLAYERS] {
        let last = self.counts.replace(counts).unwrap_or(counts);
        let mouse = self.mouse_player(pads);
        if let Some(player) = mouse.map(|index| &mut self.players[index]) {
            // Counts run down the screen; aim runs up.
            let gain = RADIANS_PER_COUNT * player.sensitivity;
            player.aim.motion[0] += (counts[0] - last[0]) * gain;
            player.aim.motion[1] -= (counts[1] - last[1]) * gain;
        }
        let drags = self.take_drags(pads);
        std::array::from_fn(|index| {
            let player = &mut self.players[index];
            let keyboard = in_view(keyboard, views[index]);
            let input = if self.count == 1 {
                (index == 0).then(|| self.active.player_input(pads, keyboard))
            } else {
                match player.holder?.source {
                    Source::KeyboardMouse => Some(PlayerInput::keyboard_mouse(keyboard)),
                    Source::Pad(channel) => {
                        PlayerInput::pad(pads, channel, (mouse == Some(index)).then_some(keyboard))
                    }
                }
            }?;
            let mut aim = player.aim;
            if let Source::Pad(channel) = input.source
                && let Some(drag) = drags[channel as usize]
            {
                for (total, moved) in player.aim.motion.iter_mut().zip(drag) {
                    *total += moved;
                }
                aim.motion = player.aim.motion;
                aim.drag = true;
                // Only this style follows a drag. The player's own choice
                // stays for their next device.
                aim.style = AimStyle::Centred;
            }
            Some(LocalInput { input, aim })
        })
    }
}

/// Moves the window pointer into one player's view. Past an edge of a split
/// view it stays at that edge.
fn in_view(mut sample: RemoteStatus, view: ViewArea) -> RemoteStatus {
    if sample.pointer_valid != 0 && view != FULL_VIEW {
        for axis in 0..2 {
            let window = (sample.pointer[axis] + 1.) * 0.5;
            let inside = (window - view[axis]) / view[axis + 2].max(f32::EPSILON);
            sample.pointer[axis] = inside.clamp(0., 1.) * 2. - 1.;
        }
    }
    sample
}

#[cfg(test)]
#[path = "tests/local_players.rs"]
mod tests;
