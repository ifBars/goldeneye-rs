//! Playback of the world sequence a trigger owns. Only its clock and trigger
//! messages run; nothing of it is drawn or heard.
use ge_assets::mission::trigger_sequences::{SequenceHold, SequenceMessage, TriggerSequence};
use ge_core::mission::triggers::{TriggerId, runtime::ItemHandle};

#[derive(Debug, Clone, PartialEq)]
pub(in crate::game) struct Sequence {
    duration: f32,
    frames_per_second: f32,
    /// In the order they fall due.
    messages: Vec<SequenceMessage>,
    /// In frame order.
    holds: Vec<SequenceHold>,
}

impl Sequence {
    /// `None` when a trigger message or a hold could not be read: playing on
    /// without it would run ahead of the original.
    pub fn new(source: TriggerSequence) -> Option<Self> {
        if source.unread_commands != 0 {
            return None;
        }
        let mut messages = source.messages;
        messages.sort_by_key(|message| message.frame);
        let mut holds = source.holds;
        holds.sort_by_key(|hold| hold.frame);
        Some(Self {
            duration: source.duration_frames as f32,
            frames_per_second: source.frames_per_second,
            messages,
            holds,
        })
    }
}

#[derive(Debug, Clone)]
pub(super) struct Playing {
    pub owner: TriggerId,
    pub item: ItemHandle,
    /// Marked for deletion: it issues nothing more and ends.
    pub deleted: bool,
    sequence: Sequence,
    frame: f32,
    issued: usize,
    passed_holds: usize,
}

impl Playing {
    pub fn new(owner: TriggerId, item: ItemHandle, sequence: Sequence) -> Self {
        Self {
            owner,
            item,
            deleted: false,
            sequence,
            frame: 0.0,
            issued: 0,
            passed_holds: 0,
        }
    }

    /// Runs the clock, but not past a hold whose resource `open` denies.
    pub fn advance(&mut self, seconds: f32, mut open: impl FnMut(u32) -> bool) {
        self.frame += seconds * self.sequence.frames_per_second;
        while let Some(hold) = self.sequence.holds.get(self.passed_holds) {
            let at = f32::from(hold.frame);
            if self.frame < at {
                break;
            }
            if !open(hold.resource) {
                self.frame = at;
                break;
            }
            self.passed_holds += 1;
        }
    }

    pub fn next_due(&mut self) -> Option<SequenceMessage> {
        let next = *self.sequence.messages.get(self.issued)?;
        if self.deleted || f32::from(next.frame) > self.frame {
            return None;
        }
        self.issued += 1;
        Some(next)
    }

    pub fn ended(&self) -> bool {
        self.deleted
            || self.frame >= self.sequence.duration
                && self.passed_holds == self.sequence.holds.len()
    }
}
