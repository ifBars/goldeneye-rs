//! Playback of the world sequence a trigger owns. Only its clock and trigger
//! messages run; nothing of it is drawn or heard.
use ge_assets::mission::trigger_sequences::{SequenceMessage, TriggerSequence};
use ge_core::mission::triggers::{TriggerId, runtime::ItemHandle};

#[derive(Debug, Clone, PartialEq)]
pub(in crate::game) struct Sequence {
    duration: f32,
    frames_per_second: f32,
    /// In the order they fall due.
    messages: Vec<SequenceMessage>,
}

impl Sequence {
    /// `None` when a trigger message could not be read: playing on without it
    /// would end the sequence as if it had been sent.
    pub fn new(source: TriggerSequence) -> Option<Self> {
        if source.unread_messages != 0 {
            return None;
        }
        let mut messages = source.messages;
        messages.sort_by_key(|message| message.frame);
        Some(Self {
            duration: source.duration_frames as f32,
            frames_per_second: source.frames_per_second,
            messages,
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
        }
    }

    pub fn advance(&mut self, seconds: f32) {
        self.frame += seconds * self.sequence.frames_per_second;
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
        self.deleted || self.frame >= self.sequence.duration
    }
}
