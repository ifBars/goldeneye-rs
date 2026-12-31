//! Playback of the world sequence a trigger owns. Only its clock, waits and
//! trigger messages run; nothing of it is drawn or heard.
use ge_assets::mission::trigger_sequences::{
    SequenceAction, SequenceCommand, TriggerSequence, Wait,
};
use ge_core::mission::triggers::{
    TriggerId,
    runtime::{ItemHandle, Message},
};

#[derive(Debug, Clone, PartialEq)]
pub(in crate::game) struct Sequence {
    duration: f32,
    frames_per_second: f32,
    /// In frame order, and in storage order within a frame.
    commands: Vec<SequenceCommand>,
}

impl Sequence {
    /// `None` when a message or a wait could not be read: playing on without
    /// it would run ahead of the original.
    pub fn new(source: TriggerSequence) -> Option<Self> {
        if source.unread_commands != 0 {
            return None;
        }
        let mut commands = source.commands;
        commands.sort_by_key(|command| command.frame);
        Some(Self {
            duration: source.duration_frames as f32,
            frames_per_second: source.frames_per_second,
            commands,
        })
    }
}

impl Sequence {
    /// Whether it waits for a player's bullet at some point.
    pub fn is_target(&self) -> bool {
        self.commands.iter().any(|command| {
            matches!(command.action, SequenceAction::Wait(Wait::Shot(mask)) if mask & PLAYER_BULLET != 0)
        })
    }
}

/// Hit type of a bullet a player fired.
const PLAYER_BULLET: u32 = 4;
/// Message code of the first segment, and how many codes jump.
const FIRST_SEGMENT: u16 = 3;
const SEGMENTS: u16 = 10;

/// A trigger message to send now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Due {
    pub message: u32,
    pub selector: u32,
}

#[derive(Debug, Clone)]
pub(super) struct Playing {
    pub owner: TriggerId,
    pub item: ItemHandle,
    /// Marked for deletion: it issues nothing more and ends.
    pub deleted: bool,
    sequence: Sequence,
    frame: f32,
    /// The next command.
    next: usize,
    /// Seconds spent at the wait that is next, while there.
    waited: Option<f32>,
    /// Messages the trigger got while the sequence waited.
    arrived: Vec<Message>,
    restarted: bool,
    forgotten: bool,
    /// A player's bullet met the object since the last wait passed.
    shot: bool,
    /// From 0 to 1, for random waits. The host's own.
    roll: f32,
}

impl Playing {
    pub fn new(owner: TriggerId, item: ItemHandle, sequence: Sequence) -> Self {
        let mixed = item.0.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        Self {
            owner,
            item,
            deleted: false,
            sequence,
            frame: 0.0,
            next: 0,
            waited: None,
            arrived: Vec::new(),
            restarted: false,
            forgotten: false,
            shot: false,
            roll: (mixed >> 40) as f32 / 0x100_0000 as f32,
        }
    }

    /// The trigger got a message. Codes 3 to 12 jump to a segment; the others
    /// count for a wait that has begun.
    pub fn message(&mut self, message: Message) {
        let code = message.raw() as u16;
        if let Some(segment) = code.checked_sub(FIRST_SEGMENT).filter(|n| *n < SEGMENTS) {
            self.jump(segment.into());
        } else if self.waited.is_some() && message.raw() != 0 {
            self.arrived.push(message);
        }
    }

    /// Goes to the start of a segment, if there is one.
    fn jump(&mut self, segment: usize) {
        let commands = &self.sequence.commands;
        let mut starts = commands
            .iter()
            .filter(|command| command.action == SequenceAction::Segment)
            .map(|command| command.frame);
        let start = match segment.checked_sub(1) {
            None => Some(0),
            Some(before) => starts.nth(before),
        };
        if let Some(start) = start {
            self.next = commands.partition_point(|command| command.frame < start);
            self.frame = f32::from(start);
            self.forget();
        }
    }

    /// Drops what the sequence was waiting on.
    fn forget(&mut self) {
        self.waited = None;
        self.arrived.clear();
        self.shot = false;
        self.forgotten = true;
    }

    /// Whether the sequence now waits for a player's bullet.
    pub fn wants_shot(&self) -> bool {
        let next = self.sequence.commands.get(self.next);
        let wait = next.map(|command| command.action);
        !self.deleted
            && self.waited.is_some()
            && matches!(wait, Some(SequenceAction::Wait(Wait::Shot(mask))) if mask & PLAYER_BULLET != 0)
    }

    /// A player's bullet met the object.
    pub fn shot(&mut self) {
        self.shot = true;
    }

    /// Whether the trigger's own mark of a message is used up. Reading it
    /// answers once.
    pub fn take_forgotten(&mut self) -> bool {
        std::mem::take(&mut self.forgotten)
    }

    pub fn frame(&self) -> f32 {
        self.frame
    }

    pub fn advance(&mut self, seconds: f32) {
        self.restarted = false;
        self.frame += seconds * self.sequence.frames_per_second;
        if let Some(waited) = &mut self.waited {
            *waited += seconds;
        }
    }

    /// The next message due by now. The clock does not pass a wait that is not
    /// over; `open` says whether a resource is above zero and `messaged` whether
    /// the trigger is marked as having got a message.
    pub fn next_due(&mut self, mut open: impl FnMut(u32) -> bool, messaged: bool) -> Option<Due> {
        while !self.deleted {
            let command = *self.sequence.commands.get(self.next)?;
            let at = f32::from(command.frame);
            if at > self.frame {
                return None;
            }
            match command.action {
                SequenceAction::Message { message, selector } => {
                    self.next += 1;
                    return Some(Due { message, selector });
                }
                SequenceAction::Wait(wait) => {
                    if !self.over(wait, &mut open, messaged && !self.forgotten) {
                        self.frame = at;
                        self.waited.get_or_insert(0.0);
                        self.arrived.clear();
                        return None;
                    }
                    self.next += 1;
                    // Only a passed message or hit uses the mark up.
                    if matches!(wait, Wait::Message(_) | Wait::AnyMessage | Wait::Shot(_)) {
                        self.forget();
                    }
                    self.waited = None;
                    self.arrived.clear();
                }
                SequenceAction::Restart => {
                    if self.restarted {
                        // Once an update, so a script without waits cannot
                        // hold the frame up.
                        self.frame = at;
                        return None;
                    }
                    self.restarted = true;
                    self.jump(0);
                }
                SequenceAction::Segment => self.next += 1,
            }
        }
        None
    }

    fn over(&self, wait: Wait, open: &mut impl FnMut(u32) -> bool, messaged: bool) -> bool {
        let waited = self.waited.unwrap_or(0.0);
        match wait {
            Wait::Resource(resource) => open(resource),
            Wait::AnyMessage => messaged,
            Wait::Message(message) => self.arrived.iter().any(|m| m.raw() == message),
            Wait::Code(code) => self.arrived.iter().any(|m| m.raw() as u16 == code),
            Wait::Seconds(seconds) => waited >= seconds,
            Wait::RandomSeconds([from, to]) => waited >= from + (to - from) * self.roll,
            Wait::Shot(mask) => self.shot && mask & PLAYER_BULLET != 0,
            Wait::Forever => false,
        }
    }

    pub fn ended(&self) -> bool {
        self.deleted || (self.frame >= self.sequence.duration && self.waited.is_none())
    }
}

#[cfg(test)]
#[path = "sequence_tests.rs"]
mod tests;
