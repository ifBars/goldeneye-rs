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
            runtime::{Message, header},
        },
    },
};

use super::{Frame, Hands, LiveTriggers, Resources};

const TUTORIAL: u32 = 0x0181_016b;
/// The sequence of the Tutorial's exit doors, which a Generic plays.
const EXIT_DOORS: u32 = 0x0400_000f;
/// Closed size of every door the Tutorial has.
const HALF_WIDTH: f32 = 1.25;
const HEIGHT: f32 = 2.25;
const HALF_THICKNESS: f32 = 0.03;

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
}

/// Whether this trigger owns a door.
pub(super) fn is_door(level: u32, kind: TriggerKind, definition: u32) -> bool {
    kind == TriggerKind::Range82
        || (level == TUTORIAL
            && kind == TriggerKind::Generic
            && definition & 0x7fff_ffff == EXIT_DOORS)
}

/// The closed door of a trigger that stands at `position`. Doors that are not
/// turned by quarters get the box around them.
pub(super) fn closed(position: [f32; 3], yaw: f32) -> Board {
    let (sin, cos) = yaw.sin_cos();
    let half = |along: f32, across: f32| along.abs() * HALF_WIDTH + across.abs() * HALF_THICKNESS;
    let [x, y, z] = position;
    let (half_x, half_z) = (half(cos, sin), half(sin, cos));
    Board {
        low: [x - half_x, y, z - half_z],
        high: [x + half_x, y + HEIGHT, z + half_z],
    }
}

impl LiveTriggers {
    /// Doors that block the way now.
    pub fn barriers(&self) -> Vec<Board> {
        let doors = self.level.doors.iter();
        doors
            .filter(|(id, _)| !self.state.doors.open.contains(id))
            .map(|(_, door)| *door)
            .collect()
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
