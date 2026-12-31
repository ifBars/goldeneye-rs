//! The part of an animation script a trigger-owned world sequence needs: its
//! length and the trigger messages it posts.
//!
//! Command `0x16000060` is recognised by the marker word every opcode-0x0b
//! record carries. Where its message and selector sit after the marker is not
//! proven, so a record is accepted only when exactly one typed message word and
//! exactly one typed link selector follow it. Anything else is counted as
//! unread rather than guessed.
use crate::{edb::Edb, frontend_script::Script};
use anyhow::{Result, ensure};

const EXTERNAL_COMMAND: u8 = 0x0b;
const MARKER_OFFSET: usize = 12;
const MESSAGE_MARKER: u32 = 0x1600_0060;
const MESSAGE_PREFIX: u32 = 0x4108;
const SELECTOR_PREFIX: u32 = 0x4901;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SequenceMessage {
    pub frame: i16,
    pub message: u32,
    pub selector: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TriggerSequence {
    pub duration_frames: u32,
    pub frames_per_second: f32,
    /// In storage order.
    pub messages: Vec<SequenceMessage>,
    /// Message commands whose operands were not recognised.
    pub unread_messages: usize,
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
        let mut unread_messages = 0;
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
            if words.next() != Some(MESSAGE_MARKER) {
                continue;
            }
            let operands: Vec<u32> = words.collect();
            match (
                only(&operands, MESSAGE_PREFIX),
                only(&operands, SELECTOR_PREFIX),
            ) {
                (Some(message), Some(selector)) => messages.push(SequenceMessage {
                    frame: command.start,
                    message,
                    selector,
                }),
                _ => unread_messages += 1,
            }
        }
        Ok(Self {
            duration_frames: header.duration_raw,
            frames_per_second: header.frames_per_second,
            messages,
            unread_messages,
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
