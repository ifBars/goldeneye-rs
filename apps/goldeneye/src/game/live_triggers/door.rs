//! Buttons and doors: which one Use would work now, and what the doors block.
//!
//! What a press sends is `ge_core`'s `range_use`. A door here is either shut or
//! gone: its box blocks from the message that closes it to the one that opens
//! it, while the original's two panels slide for 21 frames.
use std::collections::HashSet;

use ge_core::{
    combat::Board,
    mission::{
        trigger_handlers::range_use::{LOCKED, UsePoint, closes_behind, opens_for_enemy},
        trigger_scripts::program::events,
        triggers::{
            TriggerId, TriggerKind,
            runtime::{Message, code, header},
        },
    },
};

use super::{Frame, Hands, LiveTriggers, Resources};

const TUTORIAL: u32 = 0x0181_016b;
/// Sequences that Generics of the Tutorial play: its exit doors and the two
/// covers of its vent.
const EXIT_DOORS: u32 = 0x0400_000f;
const VENT_COVER: u32 = 0x0400_0000;

const OPEN: u32 = 0x4108_0010;
const CLOSE: u32 = 0x4108_0011;
/// Which of the two stands for which side is not known. They only choose the
/// panels' motion.
const FROM_BEHIND: u32 = 0x4108_0003;
const FROM_FRONT: u32 = 0x4108_0004;

/// What Use would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Offer {
    Use,
    Open,
}

#[derive(Default)]
pub(super) struct Doors {
    /// Buttons and doors that refreshed in the pass that runs.
    pub ranges: Vec<TriggerId>,
    /// What the last pass offered.
    pub offer: Option<(TriggerId, Offer)>,
    pub open: HashSet<TriggerId>,
    /// Doors that no longer offer Use.
    pub held: HashSet<TriggerId>,
    pub used: u64,
    /// A cover came off, which leaves the player crouched.
    pub crouches: bool,
}

impl Doors {
    /// A message for the sequence that plays this barrier.
    pub fn heard(&mut self, id: TriggerId, kind: Kind, message: Message) {
        match (message.code(), kind) {
            (code::FLAG_10, Kind::Door) => {
                self.open.insert(id);
            }
            (code::FLAG_11, Kind::Door) => {
                self.open.remove(&id);
            }
            (code::FLAG_10 | code::FLAG_11, Kind::Cover) => {
                self.crouches |= self.open.insert(id);
            }
            _ => {}
        }
    }
}

/// What stands in the way until a message removes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum Kind {
    /// Opens on 0x10 and closes on 0x11.
    Door,
    /// Comes off for good on either message.
    Cover,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::game) struct Barrier {
    pub kind: Kind,
    pub closed: Board,
}

impl Kind {
    /// What this trigger owns, if anything.
    pub fn of(level: u32, trigger: TriggerKind, definition: u32) -> Option<Self> {
        match (trigger, definition & 0x7fff_ffff) {
            (TriggerKind::Range82, _) => Some(Self::Door),
            (TriggerKind::Generic, EXIT_DOORS) if level == TUTORIAL => Some(Self::Door),
            (TriggerKind::Generic, VENT_COVER) if level == TUTORIAL => Some(Self::Cover),
            _ => None,
        }
    }

    /// It closed, for a trigger at `position`, in the original's size. One that
    /// is not turned by quarters gets the box around it.
    pub fn closed(self, position: [f32; 3], yaw: f32) -> Barrier {
        // Doors stand on their trigger; covers are centred on it.
        let ([width, height, thickness], drop) = match self {
            Self::Door => ([2.5, 2.25, 0.06], 0.),
            Self::Cover => ([1.1, 1.1, 0.14], 0.55),
        };
        let (sin, cos) = yaw.sin_cos();
        let half = |along: f32, across: f32| (along.abs() * width + across.abs() * thickness) / 2.;
        let [x, y, z] = position;
        let (half_x, half_z, y) = (half(cos, sin), half(sin, cos), y - drop);
        Barrier {
            kind: self,
            closed: Board {
                low: [x - half_x, y, z - half_z],
                high: [x + half_x, y + height, z + half_z],
            },
        }
    }
}

impl LiveTriggers {
    /// Doors that block the way now.
    pub fn barriers(&self) -> Vec<Board> {
        let doors = self.level.doors.iter();
        doors
            .filter(|(id, _)| !self.state.doors.open.contains(id))
            .map(|(_, door)| door.closed)
            .collect()
    }

    /// Whether the first player has to go down, once.
    pub fn take_crouch(&mut self) -> bool {
        std::mem::take(&mut self.state.doors.crouches)
    }

    /// Works the buttons and doors that refreshed in this pass, then leaves the
    /// nearest one on offer.
    pub(super) fn use_ranges(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        mut hands: Option<&mut Hands<'_>>,
        pressed: bool,
    ) {
        let ranges = std::mem::take(&mut self.state.doors.ranges);
        for &id in &ranges {
            if let Some(message) = self.door_moves(frame, id) {
                self.send(frame, resources, hands.as_deref_mut(), id, message);
            }
        }
        let nearest = ranges
            .iter()
            .filter_map(|&id| {
                let (point, offer) = self.point(id)?;
                let player = &frame.player;
                let distance = point.offered(player.position, player.yaw)?;
                Some((distance, id, point, offer))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.state.doors.offer = None;
        if let Some((_, id, point, offer)) = nearest {
            if pressed {
                self.press(frame, resources, hands.as_deref_mut(), id, point);
            } else {
                self.state.doors.offer = Some((id, offer));
            }
        }
        if let Some(hands) = hands {
            hands.offer = self.state.doors.offer.map(|(_, offer)| offer);
        }
    }

    /// What Use would do with this trigger, wherever the player is.
    fn point(&self, id: TriggerId) -> Option<(UsePoint, Offer)> {
        let node = self.runtime.graph().get(id)?;
        let volume = self.level.volumes.get(&id)?;
        if node.header() & header::DISABLED != 0 {
            return None;
        }
        let numeric = node.numeric();
        if node.kind() != TriggerKind::Range82 {
            let point = UsePoint::button(numeric, volume.position, volume.yaw)?;
            return Some((point, Offer::Use));
        }
        let doors = &self.state.doors;
        let shut = !doors.open.contains(&id) && !doors.held.contains(&id);
        if !shut || numeric[6] & LOCKED != 0 {
            return None;
        }
        let point = UsePoint::door(numeric, volume.position, volume.yaw)?;
        Some((point, Offer::Open))
    }

    /// The message a door gets because of who stands near it.
    fn door_moves(&self, frame: &Frame, id: TriggerId) -> Option<u32> {
        let node = self.runtime.graph().get(id)?;
        if node.kind() != TriggerKind::Range82 {
            return None;
        }
        let numeric = node.numeric();
        let position = self.level.volumes.get(&id)?.position;
        let mut enemies = self.state.characters.living.values();
        let enemy = enemies.any(|enemy| opens_for_enemy(numeric, position, enemy.position));
        let doors = &self.state.doors;
        if doors.open.contains(&id) {
            let left = closes_behind(numeric, position, frame.player.position);
            (left && !enemy).then_some(CLOSE)
        } else {
            (enemy && numeric[6] & LOCKED == 0 && !doors.held.contains(&id)).then_some(OPEN)
        }
    }

    fn press(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        mut hands: Option<&mut Hands<'_>>,
        id: TriggerId,
        point: UsePoint,
    ) {
        self.state.doors.used += 1;
        if point.messages {
            let behind = point.behind(frame.player.position);
            let side = if behind { FROM_BEHIND } else { FROM_FRONT };
            for message in [side, OPEN] {
                self.send(frame, resources, hands.as_deref_mut(), id, message);
            }
        }
        if point.event {
            self.drive(frame, resources, hands, |runtime, host| {
                vec![runtime.script_event(host, id, events::CONTEXT, 0)]
            });
        }
    }

    /// Sends a trigger a message in its own name.
    fn send(
        &mut self,
        frame: &Frame,
        resources: &mut dyn Resources,
        hands: Option<&mut Hands<'_>>,
        id: TriggerId,
        message: u32,
    ) {
        self.drive(frame, resources, hands, |runtime, host| {
            vec![runtime.post_message(host, id, id, Message::new(message))]
        });
    }
}
