//! The part of an animation script a trigger-owned world sequence needs: its
//! length and the trigger messages it posts.
//!
//! Command `0x16000060` is recognised by the marker word every opcode-0x0b
//! record carries. Where its message and selector sit after the marker is not
//! proven, so a record is accepted only when exactly one typed message word and
//! exactly one typed link selector follow it. Anything else is counted as
//! unread rather than guessed. Command `0x16000054`, which appears to hold the
//! sequence until a resource is above zero, is read by the same rule from its
//! one typed resource word.
use crate::{edb::Edb, frontend_script::Script};
use anyhow::{Result, ensure};

const EXTERNAL_COMMAND: u8 = 0x0b;
const MARKER_OFFSET: usize = 12;
const MESSAGE_MARKER: u32 = 0x1600_0060;
const HOLD_MARKER: u32 = 0x1600_0054;
const HOLD_PREFIX: u32 = 0x4200;
const MESSAGE_PREFIX: u32 = 0x4108;
const SELECTOR_PREFIX: u32 = 0x4901;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SequenceMessage {
    pub frame: i16,
    pub message: u32,
    pub selector: u32,
}

/// The clock stops at `frame` while `resource` is zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SequenceHold {
    pub frame: i16,
    pub resource: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TriggerSequence {
    pub duration_frames: u32,
    pub frames_per_second: f32,
    /// In storage order.
    pub messages: Vec<SequenceMessage>,
    /// In storage order.
    pub holds: Vec<SequenceHold>,
    /// Message and hold commands whose operands were not recognised.
    pub unread_commands: usize,
}

impl TriggerSequence {
    pub fn read(edb: &Edb, reference: u32, maximum_commands: usize) -> Result<Option<Self>> {
        edb.frontend_script(reference)?
            .map(|script| Self::from_script(script, maximum_commands))
            .transpose()
    }

    pub fn from_script(script: Script<'_>, maximum_commands: usize) -> Result<Self> {
        let header = script.header()?;
        ensure!(
            header.frames_per_second.is_finite() && header.frames_per_second > 0.0,
            "trigger sequence rate is not positive"
        );
        let mut messages = Vec::new();
        let mut holds = Vec::new();
        let mut unread_commands = 0;
        for command in script.commands(maximum_commands)? {
            if command.opcode != EXTERNAL_COMMAND {
                continue;
            }
            let mut words = command
                .bytes_raw
                .get(MARKER_OFFSET..)
                .unwrap_or_default()
                .chunks_exact(4)
                .map(|word| u32::from_be_bytes(word.try_into().expect("four-byte chunk")));
            let marker = words.next();
            let operands: Vec<u32> = words.collect();
            if marker == Some(HOLD_MARKER) {
                match only(&operands, HOLD_PREFIX) {
                    Some(resource) => holds.push(SequenceHold {
                        frame: command.start,
                        resource,
                    }),
                    None => unread_commands += 1,
                }
                continue;
            }
            if marker != Some(MESSAGE_MARKER) {
                continue;
            }
            match (
                only(&operands, MESSAGE_PREFIX),
                only(&operands, SELECTOR_PREFIX),
            ) {
                (Some(message), Some(selector)) => messages.push(SequenceMessage {
                    frame: command.start,
                    message,
                    selector,
                }),
                _ => unread_commands += 1,
            }
        }
        Ok(Self {
            duration_frames: header.duration_raw,
            frames_per_second: header.frames_per_second,
            messages,
            holds,
            unread_commands,
        })
    }
}

/// The single word with this high half, if there is exactly one.
fn only(words: &[u32], prefix: u32) -> Option<u32> {
    let mut found = words.iter().filter(|word| **word >> 16 == prefix);
    let first = found.next().copied();
    first.filter(|_| found.next().is_none())
}

#[cfg(test)]
#[path = "tests/trigger_sequences.rs"]
mod tests;
